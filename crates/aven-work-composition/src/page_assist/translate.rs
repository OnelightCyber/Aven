//! A page's texts put in the person's language by the model they chose for
//! pages. One request carries one small lot of texts and no tools, and no
//! conversation is kept: see [`aven_page_assist::translate`].

use std::time::Duration;

use aven_app::work_models::WorkCallSource;
use aven_core::ids::ProfileId;
use aven_core::work::model::{
    work_model_cache_key, WorkModelMessage, WorkModelPart, WorkModelProvider, WorkModelReasoning,
    WorkModelRequest, WorkModelSystemBlock, WorkModelToolChoice,
};
use aven_ipc::page_assist::{PageAssistFaultV1, WorkModelFaultV1};
use aven_page_assist::translate;

use super::port::ResolvedModel;
use super::{fault, PageAssist};

/// The longest one lot is waited for.
const LOT_TIMEOUT: Duration = Duration::from_secs(60);
/// Names these calls in the usage history kept on this computer.
const SOURCE: &str = "page-translation";

/// The model one page is translated with, from its first text to its last.
pub struct Translator {
    service: PageAssist,
    profile: ProfileId,
    model: ResolvedModel,
    system: Vec<WorkModelSystemBlock>,
    cache_key: String,
}

impl PageAssist {
    /// The model a page of `profile` would be translated with into
    /// `language`, an interface language. Nothing is sent yet.
    pub async fn translator(
        &self,
        profile: ProfileId,
        language: &str,
    ) -> Result<Translator, PageAssistFaultV1> {
        let ports = &self.shared.ports;
        let Some(language) = translate::language_name(language) else {
            return Err(PageAssistFaultV1::Unavailable);
        };
        if !ports.settings.ai_enabled(&profile) {
            return Err(PageAssistFaultV1::AiOff);
        }
        if ports.models.entry(&profile).await.is_none() {
            return Err(PageAssistFaultV1::NoModel);
        }
        let source = WorkCallSource::Page {
            conversation: SOURCE.to_owned(),
            reply: 0,
        };
        let model = ports
            .models
            .resolve(&profile, source)
            .await
            .map_err(|error| fault::model_fault(error, false))?;
        let system = vec![WorkModelSystemBlock {
            text: translate::system(language),
            cache: true,
        }];
        Ok(Translator {
            service: self.clone(),
            profile,
            cache_key: work_model_cache_key(&system, &[]),
            model,
            system,
        })
    }
}

impl Translator {
    /// Who the texts go to.
    pub fn provider(&self) -> &'static str {
        fault::provider_name(self.model.entry.model.provider)
    }

    /// The model's name, as the person chose it.
    pub fn model(&self) -> &str {
        &self.model.entry.display_name
    }

    /// Sends one lot, and reads what each of its texts became. Dropping the
    /// future cancels the call.
    pub async fn translate(
        &self,
        texts: &[String],
    ) -> Result<Vec<Option<String>>, PageAssistFaultV1> {
        // Switched off meanwhile: nothing more leaves.
        if !self.service.shared.ports.settings.ai_enabled(&self.profile) {
            return Err(PageAssistFaultV1::AiOff);
        }
        let entry = &self.model.entry;
        let request = WorkModelRequest {
            image_fence: None,
            cache_key: Some(self.cache_key.clone()),
            model: entry.model.clone(),
            system: self.system.clone(),
            tools: Vec::new(),
            messages: vec![WorkModelMessage::User(vec![WorkModelPart::Text(
                translate::request(texts),
            )])],
            max_output_tokens: translate::MAX_OUTPUT_TOKENS.min(entry.max_output.max(2_048)),
            // The person waits in front of the page, and a line of text asks
            // for little thought.
            reasoning: self
                .model
                .effort
                .filter(|_| entry.supports.reasoning)
                .map(|_| WorkModelReasoning::Low),
            native_search: false,
            parallel_tools: false,
            tool_choice: WorkModelToolChoice::Auto,
            volatile_tail: 0,
        };
        let hosted = entry.model.provider == WorkModelProvider::Cloud;
        let call = self.model.client.call(request, &|_| {});
        let outcome = match tokio::time::timeout(LOT_TIMEOUT, call).await {
            Ok(outcome) => outcome.map_err(|error| fault::model_fault(error, hosted))?,
            Err(_) => {
                return Err(PageAssistFaultV1::Model {
                    fault: WorkModelFaultV1::ProviderDown,
                    retry_after_ms: None,
                })
            }
        };
        let mut reply = String::new();
        for part in &outcome.assistant {
            if let WorkModelPart::Text(text) = part {
                reply.push_str(text);
            }
        }
        Ok(translate::answers(&reply, texts))
    }
}
