use futures::stream::TryStreamExt;
use mongodb::bson::{Bson, Document, doc, from_document};
use oximod::{_error::oximod_error::OxiModError, Model};
use serde::Deserialize;
use std::marker::PhantomData;

pub struct QueryBuilder<T> {
    filter: Document,
    limit: Option<i64>,
    skip: Option<u64>,
    sort: Option<Document>,
    _marker: PhantomData<T>,
}

impl<T> QueryBuilder<T>
where
    T: Model + for<'de> Deserialize<'de> + Send + Sync + Unpin,
{
    pub fn new() -> Self {
        Self {
            filter: doc! {},
            limit: None,
            skip: None,
            sort: None,
            _marker: PhantomData,
        }
    }

    pub fn filter<V: Into<Bson>>(mut self, field: &str, value: V) -> Self {
        self.filter.insert(field, value.into());
        self
    }

    pub async fn all(self) -> Result<Vec<T>, OxiModError> {
        let collection = T::get_collection()
            .map_err(|e| OxiModError::IndexError(format!("Failed to get collection: {}", e)))?;

        let mut find_action = collection.find(self.filter);

        if let Some(limit) = self.limit {
            find_action = find_action.limit(limit);
        }
        if let Some(skip) = self.skip {
            find_action = find_action.skip(skip);
        }
        if let Some(sort) = self.sort {
            find_action = find_action.sort(sort);
        }

        let mut cursor = find_action
            .await
            .map_err(|e| OxiModError::IndexError(format!("DB Find Error: {}", e)))?;

        let mut items = Vec::new();

        while let Some(doc) = cursor
            .try_next()
            .await
            .map_err(|e| OxiModError::IndexError(format!("DB Cursor Error: {}", e)))?
        {
            let item: T = from_document(doc)
                .map_err(|e| OxiModError::IndexError(format!("Deserialization Error: {}", e)))?;
            items.push(item);
        }

        Ok(items)
    }

    pub async fn first(mut self) -> Result<Option<T>, OxiModError> {
        self.limit = Some(1);
        let results = self.all().await?;
        Ok(results.into_iter().next())
    }
}