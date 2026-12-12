//! A saved watch view that cannot be read back names why, and the error
//! text stays the text it had when it was a plain string (#452).

use werdy_sync::{CheckpointError, SyncError, WatchView};

#[test]
fn unreadable_saved_state_is_a_corrupt_checkpoint() -> Result<(), String> {
    for saved in ["", "{", "not json", "{\"cursor\":1}"] {
        let error = WatchView::restore(saved).err();
        let Some(SyncError::CorruptCheckpoint(CheckpointError::Json(reason))) = error else {
            return Err(format!(
                "{saved:?} should be a corrupt checkpoint, got {error:?}"
            ));
        };
        assert_eq!(
            SyncError::CorruptCheckpoint(CheckpointError::Json(reason.clone())).to_string(),
            format!("invalid sync data: {reason}")
        );
    }
    Ok(())
}

#[test]
fn a_saved_view_reads_back() -> Result<(), SyncError> {
    let view = WatchView::new()?;
    let again = WatchView::restore(&view.save()?)?;
    assert!(again == view);
    Ok(())
}

#[test]
fn local_rows_keep_their_old_text() {
    assert_eq!(
        SyncError::CorruptCheckpoint(CheckpointError::LocalRows).to_string(),
        "invalid sync data: a watch view has no local rows"
    );
}
