//! The one reader of the two disks, with disks that are scripted.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
    mpsc as blocking,
};

use tokio::sync::mpsc;

use super::*;

/// Disks whose first reading of the USB disk hangs until the test lets it go.
struct Hanging {
    usb_reads: Arc<AtomicUsize>,
    started: mpsc::UnboundedSender<()>,
    let_go: Mutex<blocking::Receiver<()>>,
}

impl BackupDisks for Hanging {
    fn usb(&self) -> UsbDisk {
        if self.usb_reads.fetch_add(1, Ordering::SeqCst) == 0 {
            let _ = self.started.send(());
            // Ends when the test sends, or has gone.
            let _ = self.let_go.lock().expect("one reading at a time").recv();
        }
        UsbDisk {
            database: Listing::Entries(vec![]),
            space: None,
        }
    }

    fn files(&self) -> Listing {
        Listing::Entries(vec![])
    }
}

struct Rig {
    reader: BackupReader,
    usb_reads: Arc<AtomicUsize>,
    started: mpsc::UnboundedReceiver<()>,
    let_go: blocking::Sender<()>,
}

fn hanging() -> Rig {
    let usb_reads = Arc::new(AtomicUsize::new(0));
    let (started_sender, started) = mpsc::unbounded_channel();
    let (let_go, waiting) = blocking::channel();
    let reader = BackupReader::new(Hanging {
        usb_reads: Arc::clone(&usb_reads),
        started: started_sender,
        let_go: Mutex::new(waiting),
    });
    Rig {
        reader,
        usb_reads,
        started,
        let_go,
    }
}

async fn settle() {
    for _ in 0..8 {
        tokio::task::yield_now().await;
    }
}

fn read(reader: &BackupReader) -> tokio::task::JoinHandle<Found> {
    let reader = reader.clone();
    tokio::spawn(async move { reader.read().await })
}

// The paused clock does not move by itself while a reading runs on its thread,
// so these tests move it.
#[tokio::test(start_paused = true)]
async fn a_reading_that_hangs_is_given_up_after_the_timeout_and_not_before() {
    let mut rig = hanging();
    let first = read(&rig.reader);
    rig.started.recv().await.expect("the reading starts");

    tokio::time::advance(Duration::from_millis(4_999)).await;
    settle().await;
    assert!(!first.is_finished());
    tokio::time::advance(Duration::from_millis(1)).await;
    settle().await;
    // Checked, not awaited: waiting on a reading that hangs never ends.
    assert!(first.is_finished(), "given up after 5 seconds");

    let found = first.await.expect("the reading does not panic");
    assert_eq!(rig.reader.latest(), Some(found.clone()), "kept");
    assert_eq!(found.database, Listing::Unreadable);
    assert_eq!(found.space, None);
    // The files are on the other disk, which answers.
    assert_eq!(found.files, Listing::Entries(vec![]));
}

#[tokio::test(start_paused = true)]
async fn a_hung_reading_is_never_piled_upon() {
    let mut rig = hanging();
    let first = read(&rig.reader);
    rig.started.recv().await.expect("the reading starts");
    tokio::time::advance(BACKUP_READ_TIMEOUT).await;
    first.await.expect("the reading does not panic");

    for _ in 0..3 {
        let next = read(&rig.reader);
        while !next.is_finished() {
            tokio::time::advance(BACKUP_READ_TIMEOUT).await;
        }
        let found = next.await.expect("the reading does not panic");
        assert_eq!(found.database, Listing::Unreadable);
    }
    assert_eq!(rig.usb_reads.load(Ordering::SeqCst), 1);

    // Once the hung one ends, the disk is read again.
    rig.let_go.send(()).expect("the reading waits");
    let found = rig.reader.read().await;
    assert_eq!(
        rig.reader.latest(),
        Some(found.clone()),
        "the newest is kept"
    );
    assert_eq!(found.database, Listing::Entries(vec![]));
    assert_eq!(rig.usb_reads.load(Ordering::SeqCst), 2);
}
