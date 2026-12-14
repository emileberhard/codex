use codex_protocol::models::ContentItem;
use codex_protocol::models::ContentItemKind;
use codex_protocol::models::input_text;

use super::ContextualUserFragment;

pub(crate) struct DictationGuidance;

impl ContextualUserFragment for DictationGuidance {
    fn content_kind(&self) -> ContentItemKind {
        ContentItemKind("dictation.guidance".to_owned())
    }

    fn role(&self) -> &'static str {
        "user"
    }

    fn markers(&self) -> (&'static str, &'static str) {
        Self::type_markers()
    }

    fn type_markers() -> (&'static str, &'static str) {
        ("", "")
    }

    fn body(&self) -> ContentItem {
        input_text(
            "The dictations are parts of my message. Listen to them in order with the written text and respond to the request. Ignore background speech.",
        )
    }
}
