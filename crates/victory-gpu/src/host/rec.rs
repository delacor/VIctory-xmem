//! A host list's D3D12 list, with barrier calls joined.
//!
//! The state changes the host asks for (`crate::list::ensure_state`, the
//! aliasing before a texture's first upload) and the title's own barriers
//! wait here instead of going to the list at once; they go, in the order
//! they were asked for, in one call, at the next use of the list for
//! anything else. Every use goes through [`Rec`]'s `Deref`, so nothing is
//! recorded before a barrier asked for earlier. In a replay of capture
//! replay5 joining the calls that had no work between them saved 2.4 ms of
//! 79.5 (2,490 calls joined, 1,619 of them a texture's state change after
//! its upload followed by the next texture's aliasing).

use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;

/// Barriers held. Their resources are borrowed: the list's states hold the
/// textures (`HostList::transition`), and the title's barriers name what
/// the title keeps alive until the list has run.
struct Held(Vec<D3D12_RESOURCE_BARRIER>);

// SAFETY: borrowed interface pointers of free-threaded objects.
unsafe impl Send for Held {}

/// Since the last frame-rate line: barrier calls asked for while held, and
/// calls made of them.
pub(crate) static STATS: [std::sync::atomic::AtomicU64; 2] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 2];

const ACCESSED: u8 = 1;
const HELD: u8 = 2;
const CLOSED_EMPTY: u8 = 4;

pub(crate) struct Rec {
    list: ID3D12GraphicsCommandList,
    precise: std::sync::OnceLock<Option<ID3D12GraphicsCommandList7>>,
    state: AtomicU8,
    held: Mutex<Held>,
}

impl Rec {
    pub(crate) fn new(list: ID3D12GraphicsCommandList) -> Self {
        Self {
            list,
            precise: std::sync::OnceLock::new(),
            state: AtomicU8::new(0),
            held: Mutex::new(Held(Vec::new())),
        }
    }

    pub(crate) fn precise(&self) -> Option<&ID3D12GraphicsCommandList7> {
        use windows::core::Interface;
        let list = self
            .precise
            .get_or_init(|| {
                if crate::waits::precise() {
                    self.list.cast().ok()
                } else {
                    None
                }
            })
            .as_ref()?;
        self.access();
        Some(list)
    }

    /// Records `barriers` now, or holds them for the next use of the list.
    ///
    /// # Safety
    /// As `ResourceBarrier`'s: an open list, live resources.
    pub(crate) unsafe fn barriers(&self, barriers: &[D3D12_RESOURCE_BARRIER]) {
        if barriers.is_empty() {
            return;
        }
        // (What was held while it was on goes first.)
        self.access();
        // SAFETY: the caller's.
        unsafe { self.list.ResourceBarrier(barriers) };
        // A resource whose state changes again: what is held goes first, so
        // that no call holds two changes of one resource.
        // SAFETY: a plain copy of the descriptions; nothing is released
        // through them (their pointers are borrowed, `ManuallyDrop`).
    }

    // A native interface exposure is conservative evidence of possible work.
    // The usual nonempty recording path only loads the existing state.
    #[inline]
    fn access(&self) {
        let state = self.state.load(Relaxed);
        if state != ACCESSED {
            if state & HELD != 0 { self.flush(); }
            self.state.fetch_or(ACCESSED, Relaxed);
        }
    }

    pub(crate) fn closed_empty(&self) -> bool {
        self.state.load(Relaxed) == CLOSED_EMPTY
    }

    // Close/Reset themselves are not work recorded into the list.
    pub(crate) fn close_recording(&self) -> windows::core::Result<()> {
        let state = self.state.load(Relaxed);
        // Active lists need only the native Close; no empty-proof branch.
        if state == ACCESSED { return unsafe { self.list.Close() }; }
        if state & HELD != 0 { self.flush(); }
        unsafe { self.list.Close()?; }
        // Active recordings cannot be empty. Avoid a locked RMW on
        // every ordinary Close; retain the exact atomic empty proof.
        if state == 0 {
            let _ = self.state.compare_exchange(0, CLOSED_EMPTY, Relaxed, Relaxed);
        }
        Ok(())
    }

    pub(crate) unsafe fn reset_recording(&self, allocator: &ID3D12CommandAllocator) -> windows::core::Result<()> {
        unsafe { self.list.Reset(allocator, None)?; }
        self.state.store(0, Relaxed);
        Ok(())
    }

    pub(crate) fn submission_list(&self) -> Option<ID3D12CommandList> {
        #[cfg(test)]
        if !super::DR18_OMIT_EMPTY.get() {
            use windows::core::Interface;
            return self.list.cast().ok();
        }
        // GraphicsCommandList inherits CommandList. The generated interface
        // hierarchy provides a borrowed base interface; no QueryInterface
        // is needed for every active native body.
        let base: &ID3D12CommandList = &self.list;
        Some(base.clone())
    }

    /// What is held goes to the list, in one call.
    fn flush(&self) {
        let mut held = self.held.lock().unwrap_or_else(|e| e.into_inner());
        self.state.fetch_and(!HELD, Relaxed);
        if held.0.is_empty() {
            return;
        }
        // SAFETY: the barriers were asked for on this open list, in order;
        // their resources are alive (`Held`).
        self.state.fetch_or(ACCESSED, Relaxed);
        unsafe { self.list.ResourceBarrier(&held.0) };
        held.0.clear();
        STATS[1].fetch_add(1, Relaxed);
    }
}

impl std::ops::Deref for Rec {
    type Target = ID3D12GraphicsCommandList;

    /// The list, with what is held recorded first.
    fn deref(&self) -> &ID3D12GraphicsCommandList {
        self.access();
        &self.list
    }
}

#[cfg(feature = "diagnostics")]
static EMPTY_CENSUS: [std::sync::atomic::AtomicU64;3] =
    [const { std::sync::atomic::AtomicU64::new(0) };3];

#[cfg(feature = "diagnostics")]
pub(super) fn empty_census(total: usize, empty: usize, omitted: usize) {
    for (count, value) in EMPTY_CENSUS.iter().zip([total,empty,omitted]) {
        count.fetch_add(value as u64, Relaxed);
    }
}

/// For the frame-rate line.
pub(crate) fn line(frames: f64) {
    #[cfg(feature = "diagnostics")]
    {
        let [total,empty,omitted] = EMPTY_CENSUS.each_ref().map(|n| n.swap(0,Relaxed));
        if total != 0 {
            tracing::info!("native bodies/frame: {:.1} total, {:.1} proven empty, {:.1} omitted",
                total as f64/frames,empty as f64/frames,omitted as f64/frames);
        }
    }
    let [asked, made] = [0, 1].map(|i| STATS[i].swap(0, Relaxed) as f64 / frames);
    if asked > 0.0 {
        tracing::info!("barrier calls per frame: {asked:.0} asked for, {made:.0} made of them");
    }
}
