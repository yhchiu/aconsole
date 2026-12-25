use crate::terminal::MIB;
use std::{
    collections::VecDeque,
    sync::{
        Condvar, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};
pub fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}
#[derive(Default)]
struct State {
    data: VecDeque<u8>,
    reserved: usize,
    release_budget: usize,
    high: usize,
    closed: bool,
    pushed: Option<Instant>,
    written: Option<Instant>,
    // While tracing one key, retain the end of its first nonempty packet.
    // A subsequent key release must not overwrite either timestamp.
    input_end: Option<usize>,
}
#[derive(Default)]
pub struct Pipe {
    state: Mutex<State>,
    ready: Condvar,
    tracing: bool,
}
impl Pipe {
    pub(crate) fn new(tracing: bool) -> Self {
        Self {
            tracing,
            ..Self::default()
        }
    }
    pub fn trace_next_input(&self) {
        if self.tracing {
            let mut s = self.state.lock().unwrap();
            s.pushed = None;
            s.written = None;
            s.input_end = Some(0);
        }
    }
    pub fn timestamps(&self) -> (Option<Instant>, Option<Instant>) {
        let state = self.state.lock().unwrap();
        (state.pushed, state.written)
    }
    pub fn stats(&self) -> (usize, usize) {
        let s = self.state.lock().unwrap();
        (s.data.len() + s.reserved, s.high)
    }
    pub fn close(&self) {
        self.state.lock().unwrap().closed = true;
        self.ready.notify_all()
    }
    pub fn push(&self, data: &[u8]) -> bool {
        self.enqueue(data, None)
    }
    /// Atomically change the space held for future key releases. Ordinary
    /// input and terminal replies must leave this space free too.
    pub fn push_keys(&self, data: &[u8], release_budget: usize) -> bool {
        self.enqueue(data, Some(release_budget))
    }
    fn enqueue(&self, data: &[u8], release_budget: Option<usize>) -> bool {
        let mut s = self.state.lock().unwrap();
        let budget = release_budget.unwrap_or(s.release_budget);
        if s.closed || budget > MIB || s.data.len() + s.reserved + data.len() > MIB - budget {
            return false;
        }
        s.release_budget = budget;
        if data.is_empty() {
            return true;
        }
        s.data.extend(data);
        if self.tracing && (s.input_end.is_none() || s.pushed.is_none()) {
            s.pushed = Some(Instant::now());
            if s.input_end.is_some() {
                s.input_end = Some(s.data.len());
            }
        }
        s.high = s.high.max(s.data.len() + s.reserved);
        self.ready.notify_all();
        true
    }
    // A drained chunk remains in the byte budget until the terminal has
    // consumed it. The producer can fill only the other part of the pipe.
    pub fn consume(&self, max: usize, accept: impl FnOnce(&[u8])) -> bool {
        self.consume_timed(max, |bytes, _| accept(bytes))
    }
    pub fn consume_timed(&self, max: usize, accept: impl FnOnce(&[u8], Option<Instant>)) -> bool {
        let mut state = self.state.lock().unwrap();
        let n = max.min(state.data.len());
        if n == 0 {
            return false;
        }
        state.reserved = n;
        let bytes: Vec<_> = state.data.drain(..n).collect();
        // Take the read timestamp under the same lock as the bytes. More
        // output can arrive while the terminal parses this chunk.
        let pushed = state.pushed;
        drop(state);
        accept(&bytes, pushed);
        drop(bytes);
        self.state.lock().unwrap().reserved = 0;
        self.ready.notify_all();
        true
    }
    pub fn take(&self, max: usize) -> Vec<u8> {
        let mut s = self.state.lock().unwrap();
        let n = max.min(s.data.len());
        let bytes = s.data.drain(..n).collect();
        self.ready.notify_all();
        bytes
    }
    // One producer and one consumer per direction. Reserve space even while blocked in the OS.
    pub fn read(&self, r: &mut impl std::io::Read) -> std::io::Result<usize> {
        let mut s = self.state.lock().unwrap();
        while !s.closed && s.data.len() + s.reserved == MIB {
            s = self.ready.wait(s).unwrap()
        }
        if s.closed {
            return Ok(0);
        }
        let mut buf = [0; 16384];
        let cap = buf.len().min(MIB - s.data.len() - s.reserved);
        drop(s);
        let n = r.read(&mut buf[..cap])?;
        if self.push(&buf[..n]) { Ok(n) } else { Ok(0) }
    }
    pub fn write(&self, w: &mut impl std::io::Write) -> std::io::Result<bool> {
        let mut s = self.state.lock().unwrap();
        while !s.closed && s.data.is_empty() {
            s = self.ready.wait(s).unwrap()
        }
        if s.closed {
            return Ok(false);
        }
        let n = 16384.min(s.data.len());
        s.reserved = n;
        let mark = if self.tracing {
            match s.input_end {
                None => s.pushed,
                Some(0) => None,
                Some(end) => {
                    s.input_end = Some(end.saturating_sub(n));
                    s.pushed.filter(|_| end <= n)
                }
            }
        } else {
            None
        };
        let bytes: Vec<_> = s.data.drain(..n).collect();
        drop(s);
        let result = w.write_all(&bytes);
        let mut state = self.state.lock().unwrap();
        state.reserved = 0;
        if mark.is_some() && mark == state.pushed && result.is_ok() {
            state.written = Some(Instant::now());
        }
        result.map(|_| true)
    }
}
#[test]
fn release_capacity_is_shared_with_replies_and_freed_on_reset() {
    let pipe = Pipe::default();
    assert!(pipe.push_keys(b"a", 32));
    assert!(pipe.push(&vec![0; MIB - 33]));
    assert!(!pipe.push(b"reply"));
    assert!(!pipe.push_keys(b"b", 64));
    assert!(pipe.push_keys(&[1; 32], 0));
    assert_eq!(pipe.stats(), (MIB, MIB));
    pipe.take(64);
    assert!(pipe.push_keys(b"c", 32));
    assert!(pipe.push_keys(b"", 0));
    assert!(pipe.push(&[1; 63]));
}

#[test]
fn pressure() {
    let p = Pipe::default();
    let mut received = Vec::new();
    struct Partial<'a>(&'a mut Vec<u8>);
    impl std::io::Write for Partial<'_> {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            let n = b.len().min(31);
            self.0.extend(&b[..n]);
            Ok(n)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let data: Vec<_> = (0..MIB).map(|i| i as u8).collect();
    assert!(p.push(&data));
    assert!(!p.push(b"!"));
    while p.stats().0 > 0 {
        p.write(&mut Partial(&mut received)).unwrap();
    }
    assert_eq!(received, data);
    assert_eq!(p.stats(), (0, MIB));
    p.close();
    assert!(!p.push(b"1"));
    assert_ne!(next_id(), next_id());
}
#[test]
fn output_pressure() {
    let pipe = Pipe::default();
    let data: Vec<_> = (0..2 * MIB).map(|n| (n % 251) as u8).collect();
    assert!(pipe.push(&data[..MIB]));
    let mut received = vec![];
    std::thread::scope(|scope| {
        let producer = scope.spawn(|| {
            let mut input = &data[MIB..];
            while !input.is_empty() {
                assert!(pipe.read(&mut input).unwrap() > 0)
            }
        });
        while received.len() < data.len() {
            let before = received.len();
            if !pipe.consume(32768, |chunk| {
                if before == 0 {
                    assert_eq!(pipe.stats().0, MIB);
                    assert!(!pipe.push(b"!"));
                }
                received.extend_from_slice(chunk);
            }) {
                std::thread::yield_now()
            }
        }
        producer.join().unwrap()
    });
    assert_eq!(received, data);
    assert_eq!(pipe.stats(), (0, MIB));
    assert!(pipe.push(&data[..MIB]));
    std::thread::scope(|scope| {
        let worker = scope.spawn(|| pipe.read(&mut &b"more"[..]));
        pipe.close();
        assert_eq!(worker.join().unwrap().unwrap(), 0);
    });
}

#[test]
fn timing_is_opt_in_and_marks_both_sides_of_a_write() {
    for enabled in [false, true] {
        let pipe = Pipe::new(enabled);
        assert_eq!(pipe.timestamps(), (None, None));
        assert!(pipe.push(b"x"));
        let (pushed, written) = pipe.timestamps();
        assert_eq!(pushed.is_some(), enabled);
        assert!(written.is_none());
        assert!(pipe.write(&mut Vec::new()).unwrap());
        let (_, written) = pipe.timestamps();
        assert_eq!(written.is_some(), enabled);
        assert!(written >= pushed);
    }
}

#[test]
fn tracing_pins_the_press_even_across_a_split_write_and_release() {
    let pipe = Pipe::new(true);
    let mut sink = Vec::new();
    assert!(pipe.push(&[0; 16383]));
    pipe.trace_next_input();
    assert!(pipe.push(b""));
    assert_eq!(pipe.timestamps(), (None, None));
    assert!(pipe.push_keys(b"press", 10));
    let press = pipe.timestamps().0.unwrap();
    assert!(pipe.write(&mut sink).unwrap());
    assert_eq!(pipe.timestamps(), (Some(press), None));
    assert!(pipe.push_keys(b"release", 0));
    assert!(pipe.write(&mut sink).unwrap());
    let stamps = pipe.timestamps();
    assert_eq!(stamps.0, Some(press));
    assert!(stamps.1 >= stamps.0);
    assert!(pipe.push(b"reply"));
    assert!(pipe.write(&mut sink).unwrap());
    assert_eq!(pipe.timestamps(), stamps);
    assert!(sink.ends_with(b"pressreleasereply"));
    pipe.trace_next_input();
    assert_eq!(pipe.timestamps(), (None, None));
}

#[test]
fn a_new_read_during_parsing_cannot_relabel_the_previous_reply() {
    let pipe = Pipe::new(true);
    assert!(pipe.push(b"marker"));
    let stamp = pipe.timestamps().0.unwrap();
    assert!(pipe.consume_timed(64, |bytes, received| {
        assert!(pipe.push(b"other"));
        assert_eq!(bytes, b"marker");
        assert_eq!(received, Some(stamp));
    }));
    assert_eq!(pipe.take(64), b"other");
}
