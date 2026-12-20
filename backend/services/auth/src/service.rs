//! gRPC `AuthService` implementation.

use common::{
    grpc::to_timestamp,
    paging::{Page, Search, like_pattern},
};
use proto::auth::v1::{
    CreateUserRequest, Credentials, ListUsersRequest, ListUsersResponse, LogoutRequest, PublicKey,
    RefreshRequest, ResetPasswordRequest, SetActiveRequest, TokenPair, User,
    auth_service_server::AuthService,
};
use tonic::{Request, Response, Status};
use uuid::Uuid;

use crate::{
    checks::{check_lengths, check_role, client_ip, normalize_email, parse_user_id, to_user},
    error::AuthError,
    hash_gate::HashGate,
    password,
    sessions::{Rotation, Sessions},
    store::Store,
    throttle::{Limits, Throttle},
    tokens::{self, Subject, TokenSigner},
};

/// Minimum password length, in characters.
pub const MIN_PASSWORD_LEN: usize = 8;

/// Maximum password length, in bytes (bounds Argon2 input size).
pub const MAX_PASSWORD_BYTES: usize = 1024;
/// Maximum email length, in bytes (RFC 5321 path limit).
pub const MAX_EMAIL_BYTES: usize = 254;

/// gRPC front of the [`Store`].
#[derive(Debug)]
pub struct AuthGrpc {
    store: Store,
    sessions: Sessions,
    signer: TokenSigner,
    /// Verified against when the email is unknown, to equalise timing.
    dummy_hash: String,
    gate: HashGate,
    throttle: Throttle,
}

impl AuthGrpc {
    /// # Errors
    /// [`AuthError::Crypto`] if the dummy hash cannot be computed.
    pub fn new(store: Store, sessions: Sessions, signer: TokenSigner) -> Result<Self, AuthError> {
        let gate = HashGate::new(
            crate::hash_gate::default_permits(),
            crate::hash_gate::DEFAULT_WAIT,
        );
        Self::with_gate(store, sessions, signer, gate)
    }

    /// Like [`AuthGrpc::new`] with an explicit hashing concurrency gate.
    ///
    /// # Errors
    /// [`AuthError::Crypto`] if the dummy hash cannot be computed.
    pub fn with_gate(
        store: Store,
        sessions: Sessions,
        signer: TokenSigner,
        gate: HashGate,
    ) -> Result<Self, AuthError> {
        Ok(Self {
            throttle: sessions.throttle(Limits::default()),
            store,
            sessions,
            signer,
            dummy_hash: password::hash("dummy password for timing equalisation")?,
            gate,
        })
    }

    /// Overrides the login throttle thresholds.
    #[must_use]
    pub fn with_limits(mut self, limits: Limits) -> Self {
        self.throttle = self.throttle.with_limits(limits);
        self
    }

    /// Opens a new session and signs its first access token.
    async fn issue_pair(
        &self,
        user_id: Uuid,
        role: &str,
        email: &str,
    ) -> Result<TokenPair, AuthError> {
        let refresh_token = tokens::new_refresh_token()?;
        let sid = self
            .sessions
            .create(user_id, role, &tokens::hash_refresh_token(&refresh_token))
            .await?;
        // An admin may have disabled the account while the password was being checked;
        // their revoke ran before this session existed, so redo it.
        if self.store.active_role(user_id).await?.is_none() {
            self.revoke_with_retry(user_id).await?;
            return Err(AuthError::InvalidCredentials);
        }
        let who = Subject {
            user_id,
            role,
            sid: &sid,
            email,
        };
        self.pair(&who, refresh_token)
    }

    /// Verifies `password` under the gate; an unknown user is checked against the dummy hash so
    /// the timing is the same.
    async fn check_password(
        &self,
        user: Option<&crate::store::User>,
        password: String,
    ) -> Result<bool, AuthError> {
        let stored = user.map_or_else(|| self.dummy_hash.clone(), |u| u.password_hash.clone());
        self.gate
            .run(move || password::verify(&password, &stored))
            .await
    }

    /// Validates and hashes a new password (length rules, then Argon2 under the gate).
    async fn hash_new_password(&self, password: String) -> Result<String, AuthError> {
        if password.len() > MAX_PASSWORD_BYTES {
            return Err(AuthError::InvalidArgument(
                "password must be at most 1024 bytes",
            ));
        }
        if password.chars().count() < MIN_PASSWORD_LEN {
            return Err(AuthError::InvalidArgument(
                "password must be at least 8 characters",
            ));
        }
        self.gate.run(move || password::hash(&password)).await?
    }

    /// Creates an account with an explicit role.
    async fn create_account(
        &self,
        email: &str,
        password: String,
        role: &str,
    ) -> Result<Uuid, AuthError> {
        check_lengths(email.trim(), "")?;
        let email = normalize_email(email)?;
        check_role(role)?;
        let hash = self.hash_new_password(password).await?;
        self.store.create_user(email, &hash, role).await
    }

    /// Creates the first admin from the environment when none exists.
    ///
    /// A taken email (an ordinary user) is never promoted; nothing secret is logged.
    ///
    /// # Errors
    /// Database or hashing failures, and an invalid email or password.
    pub async fn bootstrap_admin(&self, email: &str, password: String) -> Result<(), AuthError> {
        if self.store.has_admin().await? {
            return Ok(());
        }
        log_bootstrap(self.create_account(email, password, "admin").await)
    }

    /// The database change is already committed, so a transient Redis error
    /// gets one more try before the caller is told to repeat the (idempotent) call.
    async fn revoke_with_retry(&self, id: Uuid) -> Result<(), AuthError> {
        if self.sessions.revoke_user(id).await.is_ok() {
            return Ok(());
        }
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        self.sessions.revoke_user(id).await
    }

    /// Swaps the stored refresh token hash for a new token's; the new token.
    async fn rotate_refresh(
        &self,
        sid: &str,
        (user_id, role): (Uuid, &str),
        old_hash: &str,
    ) -> Result<String, AuthError> {
        let next = tokens::new_refresh_token()?;
        let rotated = self
            .sessions
            .rotate(&Rotation {
                sid,
                user_id,
                role,
                old_hash,
                new_hash: &tokens::hash_refresh_token(&next),
            })
            .await?;
        if rotated {
            Ok(next)
        } else {
            Err(AuthError::InvalidRefreshToken)
        }
    }

    fn pair(&self, who: &Subject<'_>, refresh_token: String) -> Result<TokenPair, AuthError> {
        let (access_token, expires) = self.signer.issue_access(who)?;
        Ok(TokenPair {
            access_token,
            refresh_token,
            access_expires_at: Some(to_timestamp(expires)),
        })
    }
}

fn log_bootstrap(created: Result<Uuid, AuthError>) -> Result<(), AuthError> {
    match created {
        Ok(_) => tracing::info!("first admin created from ADMIN_EMAIL"),
        Err(AuthError::EmailTaken) => {
            tracing::warn!(
                "ADMIN_EMAIL belongs to an existing non-admin account; no admin created"
            );
        }
        Err(e) => return Err(e),
    }
    Ok(())
}

#[tonic::async_trait]
impl AuthService for AuthGrpc {
    async fn login(&self, request: Request<Credentials>) -> Result<Response<TokenPair>, Status> {
        let ip = client_ip(request.metadata());
        let creds = request.into_inner();
        check_lengths(creds.email.trim(), &creds.password)?;
        let ip = ip.as_deref();
        // Counted before any database or hashing work; same answer for unknown and known e-mails.
        self.throttle.attempt(&creds.email, ip).await?;
        let user = self.store.user_by_email(creds.email.trim()).await?;
        let ok = self.check_password(user.as_ref(), creds.password).await?;
        let Some(u) = user.filter(|u| ok && u.active) else {
            return Err(AuthError::InvalidCredentials.into());
        };
        let pair = self.issue_pair(u.id, &u.role, &u.email).await?;
        self.throttle.succeeded(&creds.email, ip).await?;
        Ok(Response::new(pair))
    }

    async fn refresh(
        &self,
        request: Request<RefreshRequest>,
    ) -> Result<Response<TokenPair>, Status> {
        let old = tokens::hash_refresh_token(&request.into_inner().refresh_token);
        let (sid, user_id) = self.live_refresh(&old).await?;
        // Checked before the token is consumed: a database error leaves it usable.
        let Some((role, email)) = self.store.active_role(user_id).await? else {
            self.sessions.revoke_user(user_id).await?;
            return Err(AuthError::InvalidRefreshToken.into());
        };
        let next = self.rotate_refresh(&sid, (user_id, &role), &old).await?;
        let who = Subject {
            user_id,
            role: &role,
            sid: &sid,
            email: &email,
        };
        Ok(Response::new(self.pair(&who, next)?))
    }

    async fn logout(&self, request: Request<LogoutRequest>) -> Result<Response<()>, Status> {
        self.sessions
            .logout(&request.into_inner().session_id)
            .await?;
        Ok(Response::new(()))
    }

    async fn get_public_key(&self, _: Request<()>) -> Result<Response<PublicKey>, Status> {
        Ok(Response::new(PublicKey {
            pem: self.signer.public_key_pem().to_owned(),
            algorithm: tokens::ALGORITHM.to_owned(),
        }))
    }

    async fn create_user(
        &self,
        request: Request<CreateUserRequest>,
    ) -> Result<Response<User>, Status> {
        let r = request.into_inner();
        let id = self.create_account(&r.email, r.password, &r.role).await?;
        let account = self
            .store
            .account(id)
            .await?
            .ok_or(AuthError::UserNotFound)?;
        Ok(Response::new(to_user(account)))
    }

    async fn list_users(
        &self,
        request: Request<ListUsersRequest>,
    ) -> Result<Response<ListUsersResponse>, Status> {
        let r = request.into_inner();
        let search = Search::parse(&r.query).map_err(AuthError::from)?;
        let page = Page::parse(r.limit.into(), r.offset.into()).map_err(AuthError::from)?;
        if !r.role.is_empty() {
            check_role(&r.role)?;
        }
        let (users, total) = self
            .store
            .list_users(
                &like_pattern(search.as_ref()),
                &r.role,
                (page.limit(), page.offset()),
            )
            .await?;
        Ok(Response::new(ListUsersResponse {
            users: users.into_iter().map(to_user).collect(),
            total,
        }))
    }

    async fn reset_password(
        &self,
        request: Request<ResetPasswordRequest>,
    ) -> Result<Response<()>, Status> {
        let r = request.into_inner();
        let id = parse_user_id(&r.user_id)?;
        let hash = self.hash_new_password(r.new_password).await?;
        self.store.set_password(id, &hash).await?;
        self.revoke_with_retry(id).await?;
        Ok(Response::new(()))
    }

    async fn set_active(
        &self,
        request: Request<SetActiveRequest>,
    ) -> Result<Response<User>, Status> {
        let r = request.into_inner();
        let id = parse_user_id(&r.user_id)?;
        let account = self.store.set_active(id, r.active).await?;
        if !r.active {
            self.revoke_with_retry(id).await?;
        }
        Ok(Response::new(to_user(account)))
    }
}

mod refresh;

#[cfg(test)]
mod tests;
