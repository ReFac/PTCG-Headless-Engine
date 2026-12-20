//! Optional local stdio bridge. Only masked candidate tokens leave a Rust
//! environment. The process on the other end scores a batch on one GPU.
//! There is at most one outstanding request per game and no network I/O.
use cardlab::neural::{
    experts::Context,
    league::{Choice, FEATURES, WIDTH},
};
use std::{
    io::{self, Read, Write},
    sync::mpsc::{self, Receiver, Sender},
};

pub(super) type Request = (Vec<u8>, Sender<[f32; WIDTH + 1]>);

pub(super) fn ask(
    tx: &Sender<Request>,
    choices: &[Choice],
    context: Option<&Context>,
) -> Result<(Vec<f32>, f32), String> {
    let mut buf = Vec::with_capacity((1 + WIDTH * FEATURES) * 4);
    buf.extend_from_slice(&(choices.len() as f32).to_le_bytes());
    for c in choices {
        buf.extend(c.x.iter().flat_map(|v| v.to_le_bytes()));
    }
    buf.resize((1 + WIDTH * FEATURES) * 4, 0);
    if let Some(x) = context {
        buf.extend(x.iter().flat_map(|v| v.to_le_bytes()));
    }
    let (send, reply) = mpsc::channel();
    tx.send((buf, send))
        .map_err(|_| "missing batch dispatcher")?;
    let answer = reply.recv().map_err(|_| "missing policy response")?;
    let probs = &answer[..choices.len()];
    if !answer[WIDTH].is_finite()
        || answer[WIDTH].abs() > 1.
        || probs.iter().any(|p| !p.is_finite() || *p < 0.)
        || (probs.iter().sum::<f32>() - 1.).abs() > 1e-4
    {
        return Err("invalid batched prediction".into());
    }
    Ok((probs.to_vec(), answer[WIDTH]))
}

pub(super) fn serve(rx: Receiver<Request>) -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    while let Ok(first) = rx.recv() {
        let rows = std::iter::once(first)
            .chain(rx.try_iter())
            .collect::<Vec<_>>();
        out.write_all(&(rows.len() as u32).to_le_bytes())?;
        for (buf, _) in &rows {
            out.write_all(buf)?;
        }
        out.flush()?;
        for (_, reply) in rows {
            let mut bytes = [0u8; (WIDTH + 1) * 4];
            input.read_exact(&mut bytes)?;
            let result = std::array::from_fn(|j| f32::from_le_bytes(bytes.as_chunks::<4>().0[j]));
            reply
                .send(result)
                .map_err(|_| io::Error::other("batch worker lost"))?;
        }
    }
    Ok(())
}
