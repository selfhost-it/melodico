//! Keep the SQL driver’s pool execution model (one checkout per stream, including implicit
//! checkouts). The clock stops before BEGIN and before dispatching any SQL.
use std::ops::Deref;

use futures_util::{TryStreamExt, future::BoxFuture, stream::BoxStream};
use sqlx::{
    Describe, Either, Execute, Executor, SqlStr, Sqlite, SqlitePool, Transaction,
    pool::PoolConnection,
    sqlite::{SqliteQueryResult, SqliteRow, SqliteStatement, SqliteTypeInfo},
};

use crate::metrics::metrics;

/// A database pool with observed acquisitions and contention errors.
#[derive(Clone, Debug)]
pub struct Pool {
    inner: SqlitePool,
    name: &'static str,
}

impl Deref for Pool {
    type Target = SqlitePool;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl Pool {
    pub(super) fn new(inner: SqlitePool, name: &'static str) -> Self {
        Self { inner, name }
    }

    pub async fn acquire(&self) -> sqlx::Result<PoolConnection<Sqlite>> {
        metrics().acquisition(self.name, self.inner.acquire()).await
    }

    pub async fn begin(&self) -> sqlx::Result<Transaction<'static, Sqlite>> {
        self.transaction(None).await
    }

    pub(super) async fn transaction(
        &self,
        statement: Option<SqlStr>,
    ) -> sqlx::Result<Transaction<'static, Sqlite>> {
        Transaction::begin(self.acquire().await?, statement)
            .await
            .inspect_err(|error| self.conflict(error))
    }

    fn conflict(&self, error: &sqlx::Error) {
        metrics().conflict(self.name, error);
    }
}

impl<'c> Executor<'c> for &Pool {
    type Database = Sqlite;

    fn fetch_many<'e, 'q: 'e, E>(
        self,
        query: E,
    ) -> BoxStream<'e, sqlx::Result<Either<SqliteQueryResult, SqliteRow>>>
    where
        E: 'q + Execute<'q, Sqlite>,
    {
        let pool = self.clone();
        Box::pin(sqlx_core::try_stream! {
            let mut conn = pool.acquire().await?;
            let mut rows = conn.fetch_many(query);
            while let Some(row) = rows.try_next().await.inspect_err(|error| pool.conflict(error))? {
                r#yield!(row);
            }
            Ok(())
        })
    }

    fn fetch_optional<'e, 'q: 'e, E>(
        self,
        query: E,
    ) -> BoxFuture<'e, sqlx::Result<Option<SqliteRow>>>
    where
        E: 'q + Execute<'q, Sqlite>,
    {
        let pool = self.clone();
        Box::pin(async move {
            pool.acquire()
                .await?
                .fetch_optional(query)
                .await
                .inspect_err(|error| pool.conflict(error))
        })
    }

    fn prepare_with<'e>(
        self,
        sql: SqlStr,
        parameters: &'e [SqliteTypeInfo],
    ) -> BoxFuture<'e, sqlx::Result<SqliteStatement>>
    where
        'c: 'e,
    {
        let pool = self.clone();
        Box::pin(async move {
            pool.acquire()
                .await?
                .prepare_with(sql, parameters)
                .await
                .inspect_err(|error| pool.conflict(error))
        })
    }

    fn describe<'e>(self, sql: SqlStr) -> BoxFuture<'e, sqlx::Result<Describe<Sqlite>>> {
        let pool = self.clone();
        Box::pin(async move {
            pool.acquire()
                .await?
                .describe(sql)
                .await
                .inspect_err(|error| pool.conflict(error))
        })
    }
}

impl<'c> sqlx::Acquire<'c> for &'c Pool {
    type Database = Sqlite;
    type Connection = PoolConnection<Sqlite>;

    fn acquire(self) -> BoxFuture<'c, sqlx::Result<Self::Connection>> {
        Box::pin(self.acquire())
    }

    fn begin(self) -> BoxFuture<'c, sqlx::Result<Transaction<'c, Sqlite>>> {
        Box::pin(async move {
            Transaction::begin(self.acquire().await?, None)
                .await
                .inspect_err(|error| self.conflict(error))
        })
    }
}
