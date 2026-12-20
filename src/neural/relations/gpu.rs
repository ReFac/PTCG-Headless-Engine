//! Optional local inference, shared across match processes. Only encoded
//! visible features are sent. The service never receives a Game or a file path.
use super::{Memory, HEADS, TOKEN};
use std::{
    io::{self, Read, Write},
    os::unix::net::UnixStream,
    sync::{
        atomic::{AtomicU64, Ordering::Relaxed},
        Mutex,
    },
    time::{Duration, Instant},
};

static REQUESTS: AtomicU64 = AtomicU64::new(0);
static ACTIONS: AtomicU64 = AtomicU64::new(0);
static FAILED: AtomicU64 = AtomicU64::new(0);
static CHECKED: AtomicU64 = AtomicU64::new(0);
static MAX_ERROR: AtomicU64 = AtomicU64::new(0);
static GPU_NS: AtomicU64 = AtomicU64::new(0);
static REFERENCE_NS: AtomicU64 = AtomicU64::new(0);
static TIES: AtomicU64 = AtomicU64::new(0);
static TIE_NS: AtomicU64 = AtomicU64::new(0);

/// Process totals for the CLI. A failed request disqualifies that run.
pub fn telemetry() -> serde_json::Value {
    serde_json::json!({
        "requests": REQUESTS.load(Relaxed), "actions": ACTIONS.load(Relaxed),
        "failures": FAILED.load(Relaxed), "checked":CHECKED.load(Relaxed),
        "max_abs_error": f32::from_bits(MAX_ERROR.load(Relaxed) as u32),
        "round_trip_ns": GPU_NS.load(Relaxed), "reference_ns": REFERENCE_NS.load(Relaxed),
        "cpu_tiebreaks": TIES.load(Relaxed), "cpu_tiebreak_ns": TIE_NS.load(Relaxed)
    })
}

pub(super) struct Client {
    stream: Mutex<Option<UnixStream>>,
    verify: bool,
}

fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    })
}

// Two physical targets can have the same card features but different links.
// Changing the order of attention reductions can flip the final few bits.
// Exact duplicates with the same links already tie on the reference path.
fn ambiguous(logits: &[f32], actions: &[Vec<f32>], memory: &Memory) -> bool {
    let mut order: Vec<_> = (0..logits.len()).collect();
    order.sort_unstable_by(|&i, &j| logits[i].total_cmp(&logits[j]));
    order.windows(2).any(|pair| {
        let (i, j) = (pair[0], pair[1]);
        logits[j] - logits[i] <= 2e-5
            && (logits[i] != logits[j]
                || memory.links[i] != memory.links[j]
                || actions[i] != actions[j])
    })
}

impl Client {
    pub(super) fn from_env(weights: &[u8]) -> io::Result<Option<Self>> {
        let Some(path) = std::env::var_os("PTCG_RELATIONS_SOCKET") else {
            return Ok(None);
        };
        let mut stream = UnixStream::connect(path)?;
        stream.set_read_timeout(Some(Duration::from_secs(4)))?;
        stream.set_write_timeout(Some(Duration::from_secs(4)))?;
        stream.write_all(b"PTG1")?;
        stream.write_all(&fingerprint(weights).to_le_bytes())?;
        let mut ack = [0; 2];
        stream.read_exact(&mut ack)?;
        if &ack != b"OK" {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unknown GPU model",
            ));
        }
        Ok(Some(Self {
            stream: Mutex::new(Some(stream)),
            verify: std::env::var_os("PTCG_RELATIONS_VERIFY").is_some(),
        }))
    }

    pub(super) fn predict(
        &self,
        state: &[f32],
        actions: &[Vec<f32>],
        memory: &Memory,
        cpu: impl FnOnce() -> Result<Vec<f32>, String>,
    ) -> Result<Vec<f32>, String> {
        let mut lock = self.stream.lock().map_err(|_| "broken relation worker")?;
        let Some(socket) = lock.as_mut() else {
            return cpu();
        };
        let start = Instant::now();
        match exchange(socket, state, actions, memory) {
            Ok(output) => {
                GPU_NS.fetch_add(start.elapsed().as_nanos() as u64, Relaxed);
                REQUESTS.fetch_add(1, Relaxed);
                ACTIONS.fetch_add(output.len() as u64, Relaxed);
                let tie = ambiguous(&output, actions, memory);
                if self.verify || tie {
                    let start = Instant::now();
                    let expected = cpu()?;
                    let elapsed = start.elapsed().as_nanos() as u64;
                    if self.verify {
                        REFERENCE_NS.fetch_add(elapsed, Relaxed);
                        let error = output
                            .iter()
                            .zip(&expected)
                            .map(|(x, y)| (x - y).abs())
                            .fold(0., f32::max);
                        CHECKED.fetch_add(output.len() as u64, Relaxed);
                        MAX_ERROR.fetch_max(u64::from(error.to_bits()), Relaxed);
                        if error > 1e-4 {
                            FAILED.fetch_add(1, Relaxed);
                            return Err(format!("relation GPU parity error {error}"));
                        }
                    }
                    if tie {
                        TIES.fetch_add(1, Relaxed);
                        TIE_NS.fetch_add(elapsed, Relaxed);
                        return Ok(expected);
                    }
                }
                Ok(output)
            }
            Err(e) => {
                // Keep the current decision legal if the worker disappeared.
                // Do not retry a possibly partial message on the same stream.
                *lock = None;
                FAILED.fetch_add(1, Relaxed);
                eprintln!("relation GPU worker failed ({e}), continuing on CPU");
                cpu()
            }
        }
    }
}

fn exchange(
    socket: &mut UnixStream,
    state: &[f32],
    actions: &[Vec<f32>],
    memory: &Memory,
) -> io::Result<Vec<f32>> {
    let (m, n) = (memory.cards.len(), actions.len());
    if m > 160 || n > 4096 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "GPU menu too large",
        ));
    }
    let size = 8 + 4 * (state.len() + m * TOKEN + n * super::mentor::ACTION);
    let mut payload = Vec::with_capacity(size + n * HEADS * m);
    payload.extend_from_slice(&(m as u32).to_le_bytes());
    payload.extend_from_slice(&(n as u32).to_le_bytes());
    for row in std::iter::once(state).chain(memory.cards.iter().chain(actions).map(Vec::as_slice)) {
        payload.extend(row.iter().flat_map(|v| v.to_le_bytes()));
    }
    debug_assert_eq!(payload.len(), size);
    payload.resize(size + n * HEADS * m, 0);
    for (role, ids) in memory.links.iter().flatten().enumerate() {
        for &index in ids {
            payload[size + role * m + index] = 1;
        }
    }
    socket.write_all(&payload)?;
    socket.read_exact(&mut payload[..4 * n])?;
    let logits: Vec<_> = payload[..4 * n]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&b| f32::from_le_bytes(b))
        .collect();
    if logits.iter().any(|x| !x.is_finite()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "non-finite GPU logits",
        ));
    }
    Ok(logits)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tie_check_distinguishes_bench_slots_from_identical_payments() {
        let mut memory = Memory {
            cards: vec![vec![0.; TOKEN]; 2],
            links: vec![[vec![], vec![0], vec![], vec![]]; 2],
        };
        let actions = vec![vec![0.; super::super::mentor::ACTION]; 2];
        assert!(!ambiguous(&[1., 1.], &actions, &memory));
        memory.links[1][1][0] = 1;
        assert!(ambiguous(&[1., 1.], &actions, &memory));
        assert!(ambiguous(&[1.000001, 1.], &actions, &memory));
        assert!(!ambiguous(&[1.001, 1.], &actions, &memory));
    }
    #[test]
    fn two_actions_keep_independent_card_roles() {
        let (mut client, mut server) = UnixStream::pair().unwrap();
        let memory = Memory {
            cards: vec![vec![0.; TOKEN]; 2],
            links: vec![
                [vec![0, 1], vec![], vec![], vec![]],
                [vec![], vec![1], vec![], vec![0]],
            ],
        };
        let actions = vec![vec![0.; super::super::mentor::ACTION]; 2];
        let worker = std::thread::spawn(move || {
            let mut body = vec![0; 8 + 4 * (256 + 2 * TOKEN + 196 * 2) + 16];
            server.read_exact(&mut body).unwrap();
            assert_eq!(&body[..8], &[2, 0, 0, 0, 2, 0, 0, 0]);
            assert_eq!(
                &body[body.len() - 16..],
                &[1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 1, 0]
            );
            server.write_all(&2.5f32.to_le_bytes()).unwrap();
            server.write_all(&(-1.5f32).to_le_bytes()).unwrap();
        });
        assert_eq!(
            exchange(&mut client, &[0.; 256], &actions, &memory).unwrap(),
            vec![2.5, -1.5]
        );
        worker.join().unwrap();
    }
}
