//! Postgres store of users.

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::AuthError;

/// A stored user.
#[derive(Debug, Clone)]
pub struct User {
    pub id: Uuid,
    pub password_hash: String,
    pub role: String,
    pub active: bool,
    pub email: String,
}

/// A user as shown to admins (no password data).
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Account {
    pub id: Uuid,
    pub email: String,
    pub role: String,
    pub active: bool,
    pub created_at: DateTime<Utc>,
}

/// Database access for the auth service.
#[derive(Debug, Clone)]
pub struct Store {
    pool: PgPool,
}

impl Store {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Applies embedded migrations.
    ///
    /// # Errors
    /// [`AuthError::Migrate`] on failure.
    pub async fn migrate(&self) -> Result<(), AuthError> {
        sqlx::migrate!("./migrations").run(&self.pool).await?;
        Ok(())
    }

    /// Checks that the database answers.
    ///
    /// # Errors
    /// [`AuthError::Db`] on failure.
    pub async fn ping(&self) -> Result<(), AuthError> {
        sqlx::query("SELECT 1").execute(&self.pool).await?;
        Ok(())
    }

    /// Inserts a user; the email is unique case-insensitively.
    ///
    /// # Errors
    /// [`AuthError::EmailTaken`] if the email exists.
    pub async fn create_user(
        &self,
        email: &str,
        password_hash: &str,
        role: &str,
    ) -> Result<Uuid, AuthError> {
        let id = Uuid::new_v4();
        let res = sqlx::query(
            "INSERT INTO users (id, email, password_hash, role) VALUES ($1, $2, $3, $4)",
        )
        .bind(id)
        .bind(email)
        .bind(password_hash)
        .bind(role)
        .execute(&self.pool)
        .await;
        match res {
            Ok(_) => Ok(id),
            Err(sqlx::Error::Database(e)) if e.is_unique_violation() => Err(AuthError::EmailTaken),
            Err(e) => Err(e.into()),
        }
    }

    /// Finds a user by email (case-insensitive).
    ///
    /// # Errors
    /// [`AuthError::Db`] on failure.
    pub async fn user_by_email(&self, email: &str) -> Result<Option<User>, AuthError> {
        let row = sqlx::query_as::<_, (Uuid, String, String, bool, String)>(
            "SELECT id, password_hash, role, active, email::text FROM users WHERE email = \
            $1::citext",
        )
        .bind(email)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(id, password_hash, role, active, email)| User {
            id,
            password_hash,
            role,
            active,
            email,
        }))
    }

    /// Current role and email of an active user; `None` if missing or deactivated.
    ///
    /// # Errors
    /// [`AuthError::Db`] on failure.
    pub async fn active_role(&self, id: Uuid) -> Result<Option<(String, String)>, AuthError> {
        let row: Option<(String, String)> =
            sqlx::query_as("SELECT role, email::text FROM users WHERE id = $1 AND active")
                .bind(id)
                .fetch_optional(&self.pool)
                .await?;
        Ok(row)
    }

    /// Whether any user has the admin role (active or not).
    ///
    /// # Errors
    /// [`AuthError::Db`] on failure.
    pub async fn has_admin(&self) -> Result<bool, AuthError> {
        Ok(
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE role = 'admin')")
                .fetch_one(&self.pool)
                .await?,
        )
    }

    /// One account by id.
    ///
    /// # Errors
    /// [`AuthError::Db`] on failure.
    pub async fn account(&self, id: Uuid) -> Result<Option<Account>, AuthError> {
        Ok(sqlx::query_as(
            "SELECT id, email::text AS email, role, active, created_at FROM users WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// One page of users ordered by creation time plus the number of users matching the
    /// same filter. `(limit, offset)` is the page window (kept as one tuple for the
    /// argument limit). `like` is a ready LIKE pattern (use [`common::sql::like_contains`]); an empty
    /// `role` matches every role.
    ///
    /// # Errors
    /// [`AuthError::Db`] on failure.
    pub async fn list_users(
        &self,
        like: &str,
        role: &str,
        (limit, offset): (i64, i64),
    ) -> Result<(Vec<Account>, i64), AuthError> {
        let users = sqlx::query_as(
            "SELECT id, email::text AS email, role, active, created_at FROM users \
             WHERE email::text ILIKE $1 ESCAPE '\\' AND ($2 = '' OR role = $2) \
             ORDER BY created_at, id LIMIT $3 OFFSET $4",
        )
        .bind(like)
        .bind(role)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await?;
        let total = sqlx::query_scalar(
            "SELECT count(*) FROM users \
             WHERE email::text ILIKE $1 ESCAPE '\\' AND ($2 = '' OR role = $2)",
        )
        .bind(like)
        .bind(role)
        .fetch_one(&self.pool)
        .await?;
        Ok((users, total))
    }

    /// Replaces the password hash.
    ///
    /// # Errors
    /// [`AuthError::UserNotFound`] for an unknown id.
    pub async fn set_password(&self, id: Uuid, password_hash: &str) -> Result<(), AuthError> {
        let done = sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1")
            .bind(id)
            .bind(password_hash)
            .execute(&self.pool)
            .await?;
        if done.rows_affected() == 0 {
            return Err(AuthError::UserNotFound);
        }
        Ok(())
    }

    /// Enables or disables a user. Disabling takes row locks on all active
    /// admins first, so two concurrent calls cannot both remove the last two.
    ///
    /// # Errors
    /// [`AuthError::UserNotFound`] for an unknown id, [`AuthError::LastAdmin`]
    /// when disabling the only active admin.
    pub async fn set_active(&self, id: Uuid, active: bool) -> Result<Account, AuthError> {
        let mut tx = self.pool.begin().await?;
        if !active {
            let admins: Vec<Uuid> = sqlx::query_scalar(
                "SELECT id FROM users WHERE role = 'admin' AND active ORDER BY id FOR UPDATE",
            )
            .fetch_all(&mut *tx)
            .await?;
            let target: Option<(String, bool)> =
                sqlx::query_as("SELECT role, active FROM users WHERE id = $1")
                    .bind(id)
                    .fetch_optional(&mut *tx)
                    .await?;
            if matches!(&target, Some((r, true)) if r == "admin") && admins.len() <= 1 {
                return Err(AuthError::LastAdmin);
            }
        }
        let account: Option<Account> = sqlx::query_as(
            "UPDATE users SET active = $2 WHERE id = $1 \
             RETURNING id, email::text AS email, role, active, created_at",
        )
        .bind(id)
        .bind(active)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        account.ok_or(AuthError::UserNotFound)
    }
}
