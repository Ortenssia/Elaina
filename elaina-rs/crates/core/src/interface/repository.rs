use futures::future::BoxFuture;

use crate::Result;

pub trait Repository<T>: Send + Sync
where
    T: Send + Sync + 'static,
{
    fn get<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<Option<T>>>;

    fn save<'a>(&'a self, value: &'a T) -> BoxFuture<'a, Result<()>>;

    fn delete<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<()>>;
}

pub trait SearchRepository<Q, T>: Send + Sync
where
    Q: Send + Sync + 'static,
    T: Send + Sync + 'static,
{
    fn search<'a>(&'a self, query: &'a Q) -> BoxFuture<'a, Result<Vec<T>>>;
}
