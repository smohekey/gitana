//! The component tells its object store whether the repository's objects are precious
//! (`extensions.preciousObjects`), from the config it validates at open, so `repack` refuses there, as
//! `git repack -d` does, and leaves every object file alone. (Repacking a repository without the
//! extension is covered by `config_includes.rs`.)

#![cfg(not(target_arch = "wasm32"))]

mod support;

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;
use gitana_object::Sha256;
use gitana_repo_host::exports::gitana::repo::porcelain::RepoError;

use self::support::{Session, build_fixture};

/// Every file under `objects/` in `git_dir`, with its bytes.
fn object_files(git_dir: &Path) -> BTreeMap<String, Vec<u8>> {
	let mut found = BTreeMap::new();
	let mut pending = vec![git_dir.join("objects")];
	while let Some(dir) = pending.pop() {
		for entry in std::fs::read_dir(&dir).expect("read objects dir").flatten() {
			let path = entry.path();
			if path.is_dir() {
				pending.push(path);
			} else {
				let relative = path.strip_prefix(git_dir).unwrap().display().to_string();
				found.insert(relative, std::fs::read(&path).expect("read object file"));
			}
		}
	}
	found
}

#[tokio::test]
async fn repack_refuses_where_objects_are_precious() -> Result<()> {
	let fixture = build_fixture::<Sha256>().await?;
	let config = fixture.dir.path().join("config");
	let mut text = std::fs::read_to_string(&config)?;
	if !text.ends_with('\n') {
		text.push('\n');
	}
	text.push_str("[extensions]\n\tpreciousObjects = true\n");
	std::fs::write(&config, text)?;
	let before = object_files(fixture.dir.path());
	assert!(!before.is_empty(), "the fixture holds objects");

	let mut session = Session::open(fixture.dir.path()).await?;
	let outcome = session
		.repo
		.gitana_repo_porcelain()
		.repository()
		.call_repack(&mut session.store, session.handle, false)
		.await?;
	match outcome {
		Err(RepoError::UnsupportedFormat(message)) => assert!(
			message.contains("cannot repack in a precious-objects repository"),
			"{message}"
		),
		other => panic!("expected a precious-objects refusal, got {other:?}"),
	}
	assert_eq!(
		object_files(fixture.dir.path()),
		before,
		"nothing written or deleted"
	);
	Ok(())
}
