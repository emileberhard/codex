use std::collections::BTreeMap;
use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

use codex_context_fragments::AnnotatedContent;
use codex_context_fragments::set_annotated_content;
use codex_context_fragments::to_annotated_content;
use codex_history::DictationAlternate;
use codex_history::ResponseItemEnvelope;
use codex_protocol::items::DictationDelivery;
use codex_protocol::items::DictationDeliveryMode;
use codex_protocol::models::AudioReference;
use codex_protocol::models::ContentItem;
use codex_protocol::models::ContentItemKind;
use codex_protocol::models::ContentItemMetadata;
use codex_protocol::models::MAX_PROMPT_AUDIO_INPUT_BYTES;
use codex_protocol::models::ResponseItem;
use codex_protocol::openai_models::InputModality;
use codex_protocol::user_input::DictationAudio;
use codex_protocol::user_input::UserInput;
use codex_user_input::ResolvedUserInput;
use codex_user_input::audio_mime_for_path;
use sha2::Digest;
use sha2::Sha256;

use crate::context::ContextualUserFragment;
use crate::context::DictationGuidance;
use crate::context_manager::sampled_through;
use crate::session::FileAudioDurations;
use crate::session::session::Session;

pub(crate) const MAX_REQUEST_AUDIO_BYTES: u64 = 64 * 1024 * 1024;

pub(super) fn display_input(input: &ResolvedUserInput) -> UserInput {
    match input {
        ResolvedUserInput::Dictation { dictation, .. } => UserInput::Text {
            text: dictation.text.clone(),
            text_elements: Vec::new(),
        },
        _ => input.to_user_input(),
    }
}

pub(super) fn join_display_text(input: &mut Vec<UserInput>) {
    let mut joined = Vec::with_capacity(input.len());
    for part in std::mem::take(input) {
        if let (
            Some(UserInput::Text {
                text: previous,
                text_elements: previous_elements,
            }),
            UserInput::Text {
                text,
                text_elements,
            },
        ) = (joined.last_mut(), &part)
        {
            let start = previous.len();
            previous.push_str(text);
            previous_elements.extend(text_elements.iter().map(|element| {
                element.map_range(|range| (range.start + start..range.end + start).into())
            }));
        } else {
            joined.push(part);
        }
    }
    *input = joined;
}

pub(super) async fn prepare(
    session: &Session,
    input: &[ResolvedUserInput],
    positions: &HashMap<usize, usize>,
    envelope: &mut ResponseItemEnvelope,
    modalities: &[InputModality],
) -> io::Result<Option<Vec<DictationDelivery>>> {
    let clips = input
        .iter()
        .enumerate()
        .filter_map(|(index, input)| match input {
            ResolvedUserInput::Dictation { path, dictation } => {
                Some((positions[&index], path.clone(), dictation.clone()))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    if clips.is_empty() {
        return Ok(None);
    }
    let supports_audio = modalities.contains(&InputModality::Audio);
    let history = if supports_audio {
        Some(session.clone_history().await)
    } else {
        None
    };
    let current_audio = envelope
        .item
        .audio_references()
        .cloned()
        .collect::<Vec<_>>();
    let prepared = tokio::task::spawn_blocking(move || {
        let mut budget = AudioBudget::new();
        if let Some(history) = history {
            let entries = history.annotated_items();
            let sampled = sampled_through(entries);
            let rejected = history.rejected_audio_file_ids();
            for entry in entries {
                for (index, audio) in entry.item.audio_parts() {
                    let already_sampled_dictation = entry.metadata.as_ref().is_some_and(|meta| {
                        meta.dictation_alternates.contains_key(&index)
                            && meta.history_sequence.is_some_and(|sequence| sequence <= sampled)
                    });
                    if !already_sampled_dictation
                        && !matches!(audio, AudioReference::File { file_id } if rejected.contains(file_id))
                    {
                        budget.reserve(audio, &history.file_audio_durations);
                    }
                }
            }
            for audio in &current_audio {
                budget.reserve(audio, &history.file_audio_durations);
            }
        }
        clips
            .into_iter()
            .map(|(position, path, dictation)| {
                let audio = prepare_clip(&path, &dictation, supports_audio, &mut budget)?;
                Ok((position, dictation, audio))
            })
            .collect::<io::Result<Vec<_>>>()
    })
    .await??;
    let mut content =
        to_annotated_content(&mut envelope.item).expect("client input is rendered as a message");
    let mut alternates = BTreeMap::new();
    let mut deliveries = Vec::with_capacity(prepared.len());
    for (ordinal, (position, dictation, audio)) in prepared.into_iter().enumerate() {
        let (mode, reason) = match audio {
            Ok(audio_url) => {
                content[position] = AnnotatedContent::from_parts(
                    ContentItem::InputAudio {
                        audio: AudioReference::Inline { audio_url },
                    },
                    ContentItemKind("user.audio".into()),
                    ContentItemMetadata::user(),
                );
                alternates.insert(position, DictationAlternate(Arc::from(dictation.text)));
                (DictationDeliveryMode::Audio, None)
            }
            Err(reason) => (DictationDeliveryMode::Text, Some(reason.to_owned())),
        };
        deliveries.push(DictationDelivery {
            ordinal,
            mode,
            reason,
        });
    }
    if !alternates.is_empty() {
        content.push(DictationGuidance.render_fragment().into_parts().1);
        envelope
            .metadata
            .get_or_insert_default()
            .dictation_alternates = alternates;
    }
    set_annotated_content(&mut envelope.item, content);
    Ok(Some(deliveries))
}

type ClipResult = Result<String, &'static str>;

fn prepare_clip(
    path: &Path,
    dictation: &DictationAudio,
    supports_audio: bool,
    budget: &mut AudioBudget,
) -> io::Result<ClipResult> {
    if dictation.text.trim().is_empty()
        || dictation.sha256.len() != 64
        || !dictation
            .sha256
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err(io::Error::other("invalid dictation text or SHA-256"));
    }
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Err("missing")),
        Err(_) => return Ok(Err("unavailable")),
    };
    let Ok(metadata) = file.metadata() else {
        return Ok(Err("unavailable"));
    };
    if !metadata.is_file() {
        return Ok(Err("unavailable"));
    }
    let keep_limit = if supports_audio {
        MAX_PROMPT_AUDIO_INPUT_BYTES / 4 * 3
    } else {
        0
    };
    let mut bytes = Vec::new();
    let mut digest = Sha256::new();
    let mut total = 0usize;
    let mut chunk = [0; 32 * 1024];
    loop {
        let size = match file.read(&mut chunk) {
            Ok(0) => break,
            Ok(size) => size,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Ok(Err("unavailable")),
        };
        total = total.saturating_add(size);
        digest.update(&chunk[..size]);
        if total <= keep_limit {
            bytes.extend_from_slice(&chunk[..size]);
        }
    }
    let digest = digest.finalize();
    if format!("{digest:x}") != dictation.sha256 {
        return Err(io::Error::other(
            "dictation audio failed SHA-256 verification",
        ));
    }
    if !supports_audio {
        return Ok(Err("modelUnsupported"));
    }
    let Some(mime) = audio_mime_for_path(path) else {
        return Ok(Err("invalidAudio"));
    };
    let encoded = mime.len() + "data:;base64,".len() + total.div_ceil(3).saturating_mul(4);
    if encoded > MAX_PROMPT_AUDIO_INPUT_BYTES {
        return Ok(Err("clipLimit"));
    }
    let Some(samples) = codex_utils_audio::validated_audio_sample_count(mime, &bytes) else {
        return Ok(Err("invalidAudio"));
    };
    if samples == 0
        || samples > codex_utils_audio::MAX_AUDIO_SECONDS * codex_utils_audio::RESPONSES_SAMPLE_RATE
    {
        return Ok(Err("clipLimit"));
    }
    if !budget.take(samples.saturating_mul(2).max(total as u64), encoded + 128) {
        return Ok(Err("requestLimit"));
    }
    Ok(Ok(codex_utils_audio::audio_data_url(mime, &bytes)))
}

struct AudioBudget {
    decoded: u64,
    encoded: usize,
}

impl AudioBudget {
    fn new() -> Self {
        Self {
            decoded: MAX_REQUEST_AUDIO_BYTES,
            encoded: codex_api::MAX_RESPONSE_MESSAGE_BYTES,
        }
    }

    fn reserve(&mut self, audio: &AudioReference, durations: &FileAudioDurations) {
        let (decoded, encoded) = audio_cost(audio, durations);
        self.encoded = self.encoded.saturating_sub(encoded);
        self.decoded = self.decoded.saturating_sub(decoded);
    }

    fn take(&mut self, decoded: u64, encoded: usize) -> bool {
        if decoded > self.decoded || encoded > self.encoded {
            return false;
        }
        self.decoded -= decoded;
        self.encoded -= encoded;
        true
    }
}

fn audio_cost(audio: &AudioReference, durations: &FileAudioDurations) -> (u64, usize) {
    let decoded = durations.responses_samples(audio).saturating_mul(2);
    match audio {
        AudioReference::Inline { audio_url } => {
            let inline_bytes = audio_url
                .split_once(',')
                .map_or(0, |(_, payload)| payload.len() as u64 / 4 * 3);
            (decoded.max(inline_bytes), audio_url.len())
        }
        AudioReference::File { .. } => (decoded, 0),
    }
}

pub(crate) fn fit_history_budget(
    items: &mut [ResponseItemEnvelope],
    durations: &FileAudioDurations,
) {
    if !items.iter().any(|entry| {
        entry
            .metadata
            .as_ref()
            .is_some_and(|meta| !meta.dictation_alternates.is_empty())
    }) {
        return;
    }
    let mut budget = AudioBudget::new();
    for entry in items.iter() {
        for (index, audio) in entry.item.audio_parts() {
            if entry
                .metadata
                .as_ref()
                .is_some_and(|meta| meta.dictation_alternates.contains_key(&index))
            {
                continue;
            }
            budget.reserve(audio, durations);
        }
    }
    for entry in items.iter_mut().rev() {
        let Some(meta) = &entry.metadata else {
            continue;
        };
        let omit = entry
            .item
            .audio_parts()
            .filter_map(|(index, audio)| {
                if !meta.dictation_alternates.contains_key(&index) {
                    return None;
                }
                let (decoded, encoded) = audio_cost(audio, durations);
                (!budget.take(decoded, encoded)).then_some(index)
            })
            .collect::<Vec<_>>();
        replace_selected(entry, |index| omit.contains(&index));
    }
}

pub(crate) fn replace_selected(
    envelope: &mut ResponseItemEnvelope,
    selected: impl Fn(usize) -> bool,
) {
    let Some(meta) = &mut envelope.metadata else {
        return;
    };
    if !meta.dictation_alternates.keys().copied().any(&selected) {
        return;
    }
    let Some(mut content) = to_annotated_content(&mut envelope.item) else {
        return;
    };
    let mut inline = 0;
    for (index, part) in content.iter_mut().enumerate() {
        if matches!(
            part.content(),
            ContentItem::InputAudio {
                audio: AudioReference::Inline { .. }
            }
        ) {
            if selected(index)
                && let Some(DictationAlternate(text)) = meta.dictation_alternates.remove(&index)
            {
                *part = AnnotatedContent::text(
                    text.as_ref(),
                    ContentItemKind("user.text".into()),
                    ContentItemMetadata::user(),
                );
                if inline < meta.inline_audio_transcripts.len() {
                    meta.inline_audio_transcripts.remove(inline);
                }
                continue;
            }
            inline += 1;
        }
    }
    if meta.dictation_alternates.is_empty() {
        let kind = DictationGuidance.content_kind();
        content.retain(|part| *part.kind() != kind);
    }
    set_annotated_content(&mut envelope.item, content);
    envelope.item.clear_encrypted_content();
}
