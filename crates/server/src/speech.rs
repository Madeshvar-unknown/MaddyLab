//! Speech on this machine: audio overviews read aloud and recordings transcribed, one at a time.

#[cfg(feature = "local-models")]
use std::sync::PoisonError;

#[cfg(feature = "local-models")]
use axum::http::StatusCode;
#[cfg(feature = "local-models")]
use maddylab_core::index::Index;
#[cfg(feature = "local-models")]
use maddylab_core::settings;
#[cfg(feature = "local-models")]
use maddylab_core::transcript;

#[cfg(feature = "local-models")]
use crate::AppState;
#[cfg(feature = "local-models")]
use crate::jobs::Progress;
#[cfg(feature = "local-models")]
use crate::notebooks::NotebookView;
#[cfg(feature = "local-models")]
use crate::studio::{read_study, update_study};
#[cfg(feature = "local-models")]
use crate::{ApiError, blocking, open_notebook, write_json};

/// Transcribes the recordings that have no transcript yet, including any a
/// restart interrupted.
#[cfg(feature = "local-models")]
pub(crate) fn start_transcriptions(state: &AppState, view: &NotebookView) {
    for source in view.sources.iter().filter(|s| s.transcribing.is_some()) {
        tokio::spawn(transcribe_source(
            state.clone(),
            view.slug.clone(),
            source.id.clone(),
        ));
    }
}

#[cfg(feature = "local-models")]
async fn transcribe_source(state: AppState, slug: String, id: String) {
    let model = download_transcriber(state.report(&format!("{slug}/sources/{id}")));
    transcribe_with(state, slug, id, model).await;
}

#[cfg(feature = "local-models")]
async fn download_transcriber(progress: impl Fn(Progress)) -> Result<(), String> {
    let dir = settings::models_dir().join("whisper");
    if !maddylab_speech::transcriber_ready(&dir) {
        progress(Progress::Downloading { done: 0, total: 0 });
        maddylab_speech::download_transcriber(&dir, |done, total| {
            progress(Progress::Downloading { done, total })
        })
        .await
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Writes a recording's transcript beside it and indexes it, once `model` is in
/// place and after any recording or transcription already running. A failure to
/// transcribe is kept beside the recording, so it is shown instead of retried.
/// A failed download says nothing about the recording, so it only takes the
/// job's place, and a restart tries again.
#[cfg(feature = "local-models")]
async fn transcribe_with(
    state: AppState,
    slug: String,
    id: String,
    model: impl Future<Output = Result<(), String>>,
) {
    let key = format!("{slug}/sources/{id}");
    if !state.claim_job(&key) {
        return;
    }
    let turn = state.speech.clone().lock_owned().await;
    if let Err(problem) = model.await {
        state.report(&key)(Progress::Failed { problem });
        return;
    }
    if let Err(problem) = transcription(&state, &slug, &id, &key).await {
        let _ = blocking({
            let (state, slug) = (state.clone(), slug.clone());
            move || {
                let lock = state.lock_for(&slug);
                let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
                let nb = open_notebook(&state, &slug)?;
                if let Some(source) = nb.source(&id) {
                    std::fs::write(nb.transcript_failure_path(source), problem)
                        .map_err(maddylab_core::Error::from)?;
                }
                Ok(())
            }
        })
        .await;
    }
    drop(turn);
    state.finish_job(&key);
}

#[cfg(feature = "local-models")]
async fn transcription(state: &AppState, slug: &str, id: &str, key: &str) -> Result<(), String> {
    let progress = state.report(key);
    let dir = settings::models_dir().join("whisper");
    let (bytes, title) = blocking({
        let (state, slug, id) = (state.clone(), slug.to_string(), id.to_string());
        move || {
            let nb = open_notebook(&state, &slug)?;
            let source = nb.source(&id).ok_or_else(|| {
                ApiError(StatusCode::NOT_FOUND, "The recording was removed.".into())
            })?;
            let bytes =
                std::fs::read(nb.source_path(source)).map_err(maddylab_core::Error::from)?;
            Ok((bytes, source.title.clone()))
        }
    })
    .await
    .map_err(|e| e.1)?;
    progress(Progress::Listening {
        done: 0.0,
        total: None,
    });
    let said = tokio::task::spawn_blocking(move || {
        let listener = maddylab_speech::listen::Listener::load(&dir).map_err(|e| e.to_string())?;
        listener
            .transcribe(&bytes, |done, total| {
                progress(Progress::Listening { done, total })
            })
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    if said.is_empty() {
        return Err("No speech was found in this recording.".into());
    }
    let said: Vec<(u64, String)> = said.into_iter().map(|s| (s.start as u64, s.text)).collect();
    let markdown = transcript::markdown(
        &title,
        "A recording, transcribed on this computer.",
        &said,
        &[],
    );
    blocking({
        let (state, slug, id) = (state.clone(), slug.to_string(), id.to_string());
        move || {
            let lock = state.lock_for(&slug);
            let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
            let nb = open_notebook(&state, &slug)?;
            let Some(source) = nb.source(&id) else {
                return Ok(());
            };
            let path = nb.transcript_path(source);
            let tmp = path.with_extension("md.tmp");
            std::fs::write(&tmp, markdown)
                .and_then(|()| std::fs::rename(&tmp, &path))
                .map_err(maddylab_core::Error::from)?;
            Index::open_synced(&nb)?;
            Ok(())
        }
    })
    .await
    .map_err(|e| e.1)
}

/// Reads an audio overview's script aloud and saves the recording beside it,
/// after any recording already running. A failure is saved with the set.
#[cfg(feature = "local-models")]
pub(crate) async fn record_audio(state: AppState, slug: String, id: String) {
    let key = format!("{slug}/studio/{id}");
    if !state.claim_job(&key) {
        return;
    }
    let turn = state.speech.clone().lock_owned().await;
    if let Err(problem) = recording(&state, &slug, &id, &key).await {
        let _ = blocking({
            let (state, slug, id) = (state.clone(), slug.clone(), id.clone());
            move || {
                update_study(&state, &slug, id, |set| {
                    if let Some(audio) = &mut set.audio {
                        audio.problem = problem;
                    }
                    Ok(())
                })
            }
        })
        .await;
    }
    drop(turn);
    state.finish_job(&key);
}

#[cfg(feature = "local-models")]
async fn recording(state: &AppState, slug: &str, id: &str, key: &str) -> Result<(), String> {
    let progress = state.report(key);
    let dir = settings::models_dir().join("kokoro");
    if !maddylab_speech::voices_ready(&dir) {
        progress(Progress::Downloading { done: 0, total: 0 });
        maddylab_speech::download_voices(&dir, |done, total| {
            progress(Progress::Downloading { done, total })
        })
        .await
        .map_err(|e| e.to_string())?;
    }
    let lines: Vec<(u8, String)> = blocking({
        let (state, slug, id) = (state.clone(), slug.to_string(), id.to_string());
        move || {
            let set = read_study(&open_notebook(&state, &slug)?, &id)?;
            Ok(set
                .audio
                .map(|a| a.lines.into_iter().map(|l| (l.host, l.text)).collect())
                .unwrap_or_default())
        }
    })
    .await
    .map_err(|e| e.1)?;
    let total = lines.len();
    progress(Progress::Speaking { done: 0, total });
    let (ogg, starts, seconds) = tokio::task::spawn_blocking(move || {
        let speaker = maddylab_speech::Speaker::load(&dir).map_err(|e| e.to_string())?;
        let rate = maddylab_speech::SAMPLE_RATE as f32;
        let mut samples = Vec::new();
        let mut starts = Vec::with_capacity(total);
        let mut previous = None;
        for (i, (host, text)) in lines.iter().enumerate() {
            // A breath between one host's lines, a longer pause when the
            // other host answers.
            let pause = match previous {
                None => 0.0,
                Some(last) if last == *host => 0.25,
                Some(_) => 0.45,
            };
            samples.extend(std::iter::repeat_n(0.0, (pause * rate) as usize));
            starts.push(samples.len() as f32 / rate);
            samples.extend(
                speaker
                    .speak(usize::from(*host), text)
                    .map_err(|e| e.to_string())?,
            );
            previous = Some(*host);
            progress(Progress::Speaking { done: i + 1, total });
        }
        let ogg = maddylab_speech::ogg_opus(&samples).map_err(|e| e.to_string())?;
        Ok::<_, String>((ogg, starts, samples.len() as f32 / rate))
    })
    .await
    .map_err(|e| e.to_string())??;
    blocking({
        let (state, slug, id) = (state.clone(), slug.to_string(), id.to_string());
        move || {
            let lock = state.lock_for(&slug);
            let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
            let nb = open_notebook(&state, &slug)?;
            let mut set = read_study(&nb, &id)?;
            let path = nb.item_path("studio", &id, "ogg")?;
            let tmp = path.with_extension("ogg.tmp");
            std::fs::write(&tmp, &ogg)
                .and_then(|()| std::fs::rename(&tmp, &path))
                .map_err(maddylab_core::Error::from)?;
            if let Some(audio) = &mut set.audio {
                for (line, start) in audio.lines.iter_mut().zip(starts) {
                    line.start = start;
                }
                audio.seconds = seconds;
            }
            write_json(&nb.item_path("studio", &id, "json")?, &set)?;
            nb.record_change(maddylab_core::notebook::ChangeKind::Studio, &id, false)?;
            Ok(())
        }
    })
    .await
    .map_err(|e| e.1)
}

#[cfg(all(test, feature = "local-models"))]
mod tests {
    use maddylab_core::notebook::Notebook;

    use super::*;
    use crate::tests::test_state;

    #[tokio::test]
    async fn a_failed_model_download_is_not_kept_against_the_recording() {
        let (state, library) = test_state("whisper-offline");
        let mut nb = Notebook::open_or_create(&library.join("talks"), "Talks").unwrap();
        let source = nb
            .add_text("In place of a recording", "Some text.")
            .unwrap();
        let offline = std::future::ready(Err("Couldn't download the model.".to_string()));
        transcribe_with(state.clone(), "talks".into(), source.id.clone(), offline).await;
        assert!(!nb.transcript_failure_path(&source).exists());
        let job = state.job(&format!("talks/sources/{}", source.id));
        assert!(matches!(job, Some(Progress::Failed { .. })));
    }
}
