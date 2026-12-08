//! Mint content-bound PO token через BotGuard (метод Kopuz, EUPL-1.2).
//!
//! Ограниченная очередь (32 запроса) и таймаут 20 сек защищают от накопления
//! зависших запросов и исчерпания памяти.

use std::sync::OnceLock;
use std::time::Duration;

use anyhow::{Context, Result};
use tokio::sync::{mpsc, oneshot};

const BOTGUARD_QUEUE_CAPACITY: usize = 32;
const BOTGUARD_MINT_TIMEOUT: Duration = Duration::from_secs(20);

struct MintRequest {
    video_id: String,
    reply: oneshot::Sender<Result<String>>,
}

static MINTER: OnceLock<mpsc::Sender<MintRequest>> = OnceLock::new();

/// Mint PO token для идентификатора (video_id для content-bound или visitor_data для session-bound).
pub async fn mint_pot(ident: &str) -> Result<String> {
    let tx = MINTER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<MintRequest>(BOTGUARD_QUEUE_CAPACITY);
        std::thread::Builder::new()
            .name("vessel-botguard".into())
            .stack_size(8 * 1024 * 1024)
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("botguard runtime");
                rt.block_on(run_minter(rx));
            })
            .expect("spawn botguard thread");
        tx
    });

    let (reply_tx, reply_rx) = oneshot::channel();
    tokio::time::timeout(
        Duration::from_secs(5),
        tx.send(MintRequest {
            video_id: ident.to_string(),
            reply: reply_tx,
        }),
    )
    .await
    .context("botguard queue full")?
    .map_err(|_| anyhow::anyhow!("botguard channel closed"))?;

    tokio::time::timeout(BOTGUARD_MINT_TIMEOUT, reply_rx)
        .await
        .context("botguard mint timed out")?
        .context("botguard mint dropped")?
}

/// Mint content-bound PO token для video_id.
pub async fn mint_content_pot(video_id: &str) -> Result<String> {
    mint_pot(video_id).await
}

async fn run_minter(mut rx: mpsc::Receiver<MintRequest>) {
    let mut warm: Option<rustypipe_botguard::Botguard> = None;
    while let Some(req) = rx.recv().await {
        if warm.is_none() {
            match tokio::time::timeout(
                BOTGUARD_MINT_TIMEOUT,
                rustypipe_botguard::BotguardBuilder::new().init(),
            )
            .await
            {
                Ok(Ok(bg)) => {
                    crate::dlog!("[POT] botguard ready");
                    warm = Some(bg);
                }
                Ok(Err(e)) => {
                    crate::dlog!("[POT] botguard init failed: {e}");
                    let _ = req.reply.send(Err(anyhow::anyhow!("botguard init: {e}")));
                    continue;
                }
                Err(_) => {
                    crate::dlog!("[POT] botguard init timed out");
                    let _ = req
                        .reply
                        .send(Err(anyhow::anyhow!("botguard init timed out")));
                    continue;
                }
            }
        }
        let bg = warm.as_mut().unwrap();
        match tokio::time::timeout(BOTGUARD_MINT_TIMEOUT, bg.mint_token(&req.video_id)).await {
            Ok(Ok(token)) => {
                crate::dlog!("[POT] minted len={} for {}", token.len(), req.video_id);
                let _ = req.reply.send(Ok(token));
            }
            Ok(Err(e)) => {
                crate::dlog!("[POT] mint failed for {}: {e}", req.video_id);
                warm = None;
                let _ = req.reply.send(Err(anyhow::anyhow!("botguard mint: {e}")));
            }
            Err(_) => {
                crate::dlog!("[POT] mint timed out for {}", req.video_id);
                warm = None;
                let _ = req
                    .reply
                    .send(Err(anyhow::anyhow!("botguard mint timed out")));
            }
        }
    }
}
