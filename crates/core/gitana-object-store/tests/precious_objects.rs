//! A repository whose objects are precious (`extensions.preciousObjects`, which whoever opens the store
//! reads from the validated config) keeps every object, as git does: the store refuses to prune or
//! repack there and deletes nothing. A store that hasn't been told whether its objects are precious
//! refuses too, so deleting needs a positive answer.

use std::collections::HashSet;

use gitana_file_store::FileStore;
use gitana_file_store_memory::MemoryFileStore;
use gitana_object::{ObjectId, ObjectKind, Sha256};
use gitana_object_store::{ObjectStore, ObjectStoreError};

/// A memory store, told `precious` (or nothing, when `None`), holding two loose objects that nothing
/// keeps, so a prune would delete both.
async fn store_told(
	precious: Option<bool>,
) -> (ObjectStore<MemoryFileStore, Sha256>, Vec<ObjectId<Sha256>>) {
	let store = ObjectStore::new(MemoryFileStore::new());
	let store = match precious {
		Some(precious) => store.with_precious_objects(precious),
		None => store,
	};
	let mut ids = Vec::new();
	for content in [&b"one\n"[..], b"two\n"] {
		ids.push(store.write_object(ObjectKind::Blob, content).await.unwrap());
	}
	(store, ids)
}

/// Every file in the store and its bytes (`list_prefix` lists one directory's children, so walk down).
async fn files_of(store: &ObjectStore<MemoryFileStore, Sha256>) -> Vec<(String, Vec<u8>)> {
	let mut files = Vec::new();
	let mut pending = vec![String::new()];
	while let Some(dir) = pending.pop() {
		for path in store.file_store().list_prefix(&dir).await.unwrap() {
			let below = format!("{path}/");
			if store
				.file_store()
				.list_prefix(&below)
				.await
				.unwrap()
				.is_empty()
			{
				files.push((
					path.clone(),
					store.file_store().read_path(&path).await.unwrap(),
				));
			} else {
				pending.push(below);
			}
		}
	}
	files.sort();
	files
}

fn refusal(result: Result<impl std::fmt::Debug, ObjectStoreError>) -> String {
	match result {
		Err(ObjectStoreError::PreciousObjects(message)) => message,
		other => panic!("expected a precious-objects refusal, got {other:?}"),
	}
}

/// Prune, repack and geometric repack each refuse with a message containing `expected`, and the store's
/// files are left byte for byte.
async fn all_refuse(precious: Option<bool>, expected: &str) {
	let (store, ids) = store_told(precious).await;
	let before = files_of(&store).await;
	assert!(
		before
			.iter()
			.filter(|(path, _)| path.starts_with("objects/"))
			.count()
			>= 2,
		"{precious:?}: the walk sees the loose objects: {before:?}"
	);
	let prune = refusal(store.prune_loose(&HashSet::new()).await);
	assert!(
		prune.contains("cannot prune") && prune.contains(expected),
		"{precious:?}: {prune}"
	);
	for repack in [
		refusal(store.repack(u64::MAX).await),
		refusal(store.repack_geometric(u64::MAX, 2).await),
	] {
		assert!(
			repack.contains("cannot repack") && repack.contains(expected),
			"{precious:?}: {repack}"
		);
	}
	assert_eq!(
		files_of(&store).await,
		before,
		"{precious:?}: nothing written or deleted"
	);
	for id in &ids {
		assert!(
			store.read_object(id).await.is_ok(),
			"{precious:?}: {id:?} kept"
		);
	}
}

#[tokio::test]
async fn a_precious_repository_is_never_pruned_or_repacked() {
	all_refuse(Some(true), "precious-objects repository").await;
}

#[tokio::test]
async fn a_store_not_told_refuses_to_delete() {
	all_refuse(None, "wasn't told").await;
	let (store, _) = store_told(None).await;
	assert_eq!(store.precious_objects(), None);
}

#[tokio::test]
async fn a_store_told_its_objects_are_not_precious_prunes_as_before() {
	let (store, ids) = store_told(Some(false)).await;
	assert_eq!(store.precious_objects(), Some(false));
	let report = store.prune_loose(&HashSet::new()).await.unwrap();
	assert_eq!(report.pruned, ids.len());
}
