//! gRPC `CatalogService` implementation.

use std::collections::HashMap;

use common::grpc::to_timestamp;
use prost_types::Struct;
use proto::catalog::v1::{
    FormSchema, Matrix, Snapshot, Table, Version, VersionList, VersionRef,
    catalog_service_server::CatalogService,
};
use serde_json::Value;
use tonic::{Request, Response, Status};

use crate::{
    error::CatalogError,
    store::{Store, VersionInfo},
};

/// Snapshots can far exceed tonic's 4 MB default message size.
pub const MAX_MESSAGE_SIZE: usize = 256 * 1024 * 1024;

/// gRPC front of the [`Store`].
#[derive(Debug, Clone)]
pub struct CatalogGrpc {
    store: Store,
}

impl CatalogGrpc {
    #[must_use]
    pub fn new(store: Store) -> Self {
        Self { store }
    }
}

#[tonic::async_trait]
impl CatalogService for CatalogGrpc {
    async fn list_versions(&self, _: Request<()>) -> Result<Response<VersionList>, Status> {
        let versions = self.store.list_versions().await?;
        Ok(Response::new(VersionList {
            versions: versions.into_iter().map(to_version).collect(),
        }))
    }

    async fn get_active_version(&self, _: Request<()>) -> Result<Response<Version>, Status> {
        Ok(Response::new(to_version(
            self.store.active_version().await?,
        )))
    }

    async fn get_form_schema(
        &self,
        request: Request<VersionRef>,
    ) -> Result<Response<FormSchema>, Status> {
        let fs = self.store.form_schema(request.into_inner().version).await?;
        Ok(Response::new(FormSchema {
            version: fs.version,
            schema: Some(json_to_struct(fs.schema)?),
        }))
    }

    async fn get_snapshot(
        &self,
        request: Request<VersionRef>,
    ) -> Result<Response<Snapshot>, Status> {
        let snap = self.store.snapshot(request.into_inner().version).await?;
        let mut tables = HashMap::new();
        for (name, rows) in snap.tables {
            let rows = rows
                .into_iter()
                .map(json_to_struct)
                .collect::<Result<Vec<_>, _>>()?;
            tables.insert(name, Table { rows });
        }
        Ok(Response::new(Snapshot {
            version: snap.version,
            tables,
        }))
    }

    async fn get_matrix(&self, _: Request<()>) -> Result<Response<Matrix>, Status> {
        let m = self.store.matrix().await?;
        Ok(Response::new(Matrix {
            source: m.source,
            updated_at: Some(to_timestamp(m.updated_at)),
            data: Some(json_to_struct(m.data)?),
        }))
    }
}

fn to_version(v: VersionInfo) -> Version {
    Version {
        id: v.id,
        created_at: Some(to_timestamp(v.created_at)),
        source: v.source,
        active: v.active,
    }
}

fn json_to_struct(value: Value) -> Result<Struct, CatalogError> {
    match value {
        Value::Object(map) => Ok(proto::structs::to_struct(&map)),
        _ => Err(CatalogError::InvalidData("expected a JSON object")),
    }
}
