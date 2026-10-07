pub mod extractors;
pub mod indexer;
#[cfg(test)]
mod indexer_tests;
mod resolver;
mod service;
pub use service::StardustResourcesService;
#[cfg(test)]
mod tests;
