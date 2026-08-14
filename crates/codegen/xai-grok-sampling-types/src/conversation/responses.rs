//! Responses API wire format.

use super::*;

/// Resolve an opaque attachment part back to a Responses input item.
///
/// When `provider` matches `Responses`, the wire object is replayed verbatim
/// (e.g. `input_file` with `file_id`/`file_data`, or a vendor content type).
/// Otherwise a text marker is substituted so an incompatible attachment is
/// visible rather than silently dropped.
fn opaque_responses_input(provider: OpaqueProvider, wire: &serde_json::Value) -> rs::InputContent {
    if provider == OpaqueProvider::Responses {
        if let Ok(content) = serde_json::from_value::<rs::InputContent>(wire.clone()) {
            return content;
        }
    }
    let type_hint = wire
        .as_object()
        .and_then(|m| m.get("type"))
        .and_then(|v| v.as_str())
        .unwrap_or("<unknown>");
    rs::InputContent::InputText(rs::InputTextContent {
        text: format!("[attachment: {type_hint} from {provider:?} backend]"),
    })
}

/// Flatten `response.output` into `ConversationItem`s, preserving emission
/// order. Replaying that order byte for byte on the next turn is what keeps
/// the server-side prefix cache hot.
pub fn response_to_conversation_items(response: rs::Response) -> Vec<ConversationItem> {
    let model_id = response.model.clone();
    let model_fingerprint = response
        .metadata
        .as_ref()
        .and_then(|m| m.get("system_fingerprint"))
        .cloned()
        .filter(|s| !s.is_empty());
    let reasoning_effort = response
        .reasoning
        .as_ref()
        .and_then(|r| r.effort.clone())
        .map(crate::ReasoningEffort::from_responses_api);

    let mut items: Vec<ConversationItem> = Vec::with_capacity(response.output.len() + 1);
    let mut content = String::new();
    let mut tool_calls: Vec<ToolCall> = Vec::new();
    let mut backend_tool_count: usize = 0;

    for item in response.output {
        match item {
            rs::OutputItem::Message(msg) => {
                for content_part in msg.content {
                    let visible_text = match content_part {
                        rs::OutputMessageContent::OutputText(text_content) => text_content.text,
                        // Refusals are visible model output. Preserve them as
                        // assistant content instead of silently dropping a
                        // compliant Responses terminal payload.
                        rs::OutputMessageContent::Refusal(refusal_content) => {
                            refusal_content.refusal
                        }
                    };
                    if !content.is_empty() {
                        content.push('\n');
                    }
                    content.push_str(&visible_text);
                }
            }
            rs::OutputItem::FunctionCall(fc) => {
                // Tied to the assistant turn: a ToolResult must follow each
                // one in conversation order, so they are not siblings.
                tool_calls.push(ToolCall {
                    id: Arc::<str>::from(fc.call_id),
                    name: fc.name,
                    arguments: Arc::<str>::from(fc.arguments),
                });
            }
            rs::OutputItem::Reasoning(r) => {
                items.push(ConversationItem::Reasoning(r));
            }
            // Already run server-side; kept so later turns replay the same
            // context.
            rs::OutputItem::WebSearchCall(ws) => {
                backend_tool_count += 1;
                items.push(ConversationItem::BackendToolCall(BackendToolCallItem {
                    kind: BackendToolKind::WebSearch(ws),
                }));
            }
            rs::OutputItem::CustomToolCall(ct) => {
                backend_tool_count += 1;
                items.push(ConversationItem::BackendToolCall(BackendToolCallItem {
                    kind: BackendToolKind::XSearch(ct),
                }));
            }
            rs::OutputItem::CodeInterpreterCall(ci) => {
                backend_tool_count += 1;
                items.push(ConversationItem::BackendToolCall(BackendToolCallItem {
                    kind: BackendToolKind::CodeInterpreter(ci),
                }));
            }
            // Everything else the Responses API can legally emit:
            // `mcp_call`, `mcp_list_tools`, `mcp_approval_request`,
            // `file_search_call`, `image_generation_call`, `computer_call`,
            // `local_shell_call`, `shell_call` / `shell_call_output`,
            // `apply_patch_call` / `apply_patch_call_output`, `compaction`.
            //
            // These used to be counted (or ignored) and then discarded. That
            // destroyed a generated image outright and silently shortened the
            // replayed prefix on the following turn. Re-serializing the item
            // keeps the discriminant and body so it can be sent back unchanged.
            other => {
                backend_tool_count += 1;
                match serde_json::to_value(&other) {
                    Ok(serde_json::Value::Object(wire)) => {
                        items.push(ConversationItem::BackendToolCall(BackendToolCallItem {
                            kind: BackendToolKind::Other(BackendToolOther { wire }),
                        }));
                    }
                    // `OutputItem` is an internally-tagged enum, so it always
                    // serializes to an object; a non-object or an error means
                    // the payload held something unrepresentable. Log it rather
                    // than fabricating an item with no body.
                    Ok(_) | Err(_) => {
                        tracing::warn!(
                            "dropped a backend output item that would not serialize to an object"
                        );
                    }
                }
            }
        }
    }

    if backend_tool_count > 0 {
        tracing::info!(
            backend_tool_count,
            "response contained backend-executed tool calls"
        );
    }

    tracing::info!(model_id = %model_id, ?model_fingerprint, ?reasoning_effort, "response_to_conversation_items setting model metadata on AssistantItem");
    items.push(ConversationItem::Assistant(AssistantItem {
        content: Arc::<str>::from(content),
        tool_calls,
        model_id: Some(model_id),
        model_fingerprint,
        reasoning_effort,
    }));

    items
}

impl From<&ConversationRequest> for rs::CreateResponse {
    fn from(req: &ConversationRequest) -> Self {
        let input = build_responses_input(req);
        let tools = build_responses_tools(req);

        let tool_choice = req.tool_choice.as_ref().map(|tc| match tc {
            ConversationToolChoice::Auto => rs::ToolChoiceParam::Mode(rs::ToolChoiceOptions::Auto),
            ConversationToolChoice::None => rs::ToolChoiceParam::Mode(rs::ToolChoiceOptions::None),
            ConversationToolChoice::Required => {
                rs::ToolChoiceParam::Mode(rs::ToolChoiceOptions::Required)
            }
            ConversationToolChoice::Function(name) => {
                rs::ToolChoiceParam::Function(rs::ToolChoiceFunction { name: name.clone() })
            }
        });

        let text = req
            .json_schema
            .as_ref()
            .map(|schema| rs::ResponseTextParam {
                format: rs::TextResponseFormatConfiguration::JsonSchema(
                    rs::ResponseFormatJsonSchema {
                        description: None,
                        name: STRUCTURED_OUTPUT_SCHEMA_NAME.to_string(),
                        schema: Some(schema.clone()),
                        strict: Some(true),
                    },
                ),
                verbosity: None,
            });

        rs::CreateResponse {
            background: None,
            conversation: None,
            include: None,
            input,
            instructions: None,
            max_output_tokens: req.max_output_tokens,
            max_tool_calls: None,
            metadata: None,
            model: req.model.clone(),
            parallel_tool_calls: None,
            previous_response_id: None,
            prompt: None,
            prompt_cache_key: req.prompt_cache_key.clone(),
            prompt_cache_retention: None,
            reasoning: Some(rs::Reasoning {
                effort: req.reasoning_effort.map(|e| e.to_responses_api()),
                summary: Some(rs::ReasoningSummary::Concise),
            }),
            safety_identifier: None,
            service_tier: None,
            store: None,
            stream: None,
            stream_options: None,
            temperature: req.temperature,
            text,
            tool_choice,
            tools: if tools.is_empty() { None } else { Some(tools) },
            top_logprobs: None,
            top_p: req.top_p,
            truncation: None,
        }
    }
}

/// Reasoning items stay top-level siblings rather than folding into the
/// assistant, so the input replays the model's original order.
pub(super) fn build_responses_input(req: &ConversationRequest) -> rs::InputParam {
    let items: Vec<rs::InputItem> = req
        .items
        .iter()
        .flat_map(|item| conversation_item_to_input_items(item, req.supports_vision))
        .collect();
    rs::InputParam::Items(items)
}

/// Capture provider-bound opaque content and backend items with the positions
/// they will occupy in the typed Responses input array.
///
/// The upstream request structs are intentionally used for validation and for
/// every standard field. Their closed enums cannot retain arbitrary extensions,
/// though, so the HTTP client restores only these recorded original values after
/// serialization. The positional ledger is calculated from the same conversion
/// rules as `conversation_item_to_input_items`, which keeps it stable without
/// relying on ids that some input messages do not carry.
pub fn responses_raw_input_overrides(
    req: &ConversationRequest,
) -> (
    Vec<crate::ResponsesRawContentOverride>,
    Vec<crate::ResponsesRawItemOverride>,
) {
    let mut content_overrides = Vec::new();
    let mut item_overrides = Vec::new();
    let mut input_index = 0usize;

    for item in &req.items {
        match item {
            ConversationItem::System(_) => input_index += 1,
            ConversationItem::User(user) => {
                // A user item is always one EasyMessage. The structured content
                // index counts only parts emitted by the typed converter: an
                // image dropped for lack of vision support has no slot to patch.
                let mut content_index = 0usize;
                for part in &user.content {
                    match part {
                        ContentPart::Text { .. } => content_index += 1,
                        ContentPart::Image { .. } if req.supports_vision => content_index += 1,
                        ContentPart::Image { .. } => {}
                        ContentPart::Opaque { provider, wire }
                            if *provider == OpaqueProvider::Responses =>
                        {
                            // The helper must be able to form a typed content
                            // slot before we replace it. Otherwise its visible
                            // marker is the deliberate degradation path.
                            if serde_json::from_value::<rs::InputContent>(wire.clone()).is_ok() {
                                content_overrides.push(crate::ResponsesRawContentOverride {
                                    input_index,
                                    content_index,
                                    wire: wire.clone(),
                                });
                            }
                            content_index += 1;
                        }
                        ContentPart::Opaque { .. } => content_index += 1,
                    }
                }
                input_index += 1;
            }
            ConversationItem::Reasoning(_) | ConversationItem::ToolResult(_) => input_index += 1,
            ConversationItem::Assistant(assistant) => {
                if !assistant.content.is_empty() {
                    input_index += 1;
                }
                input_index += assistant.tool_calls.len();
            }
            ConversationItem::BackendToolCall(backend) => {
                // Known typed tool variants never need patching. For Other,
                // mirror the conversion function: raw replay is valid only if
                // it parses as an input `Item`; output-only/vendor shapes use a
                // marker and must not replace it with a request-rejected object.
                if let BackendToolKind::Other(other) = &backend.kind {
                    let wire = serde_json::Value::Object(other.wire.clone());
                    if serde_json::from_value::<rs::Item>(wire.clone()).is_ok() {
                        item_overrides.push(crate::ResponsesRawItemOverride { input_index, wire });
                    }
                }
                input_index += 1;
            }
        }
    }

    (content_overrides, item_overrides)
}

/// Restore opaque provider-bound input values after `async-openai` serializes
/// its closed enums. Invalid/misaligned indexes are deliberately ignored with a
/// warning: sending raw data into a different message would be worse than the
/// visible marker the typed conversion already produced.
pub fn patch_responses_raw_input_overrides(
    body: &mut serde_json::Value,
    content_overrides: &[crate::ResponsesRawContentOverride],
    item_overrides: &[crate::ResponsesRawItemOverride],
) {
    let Some(input) = body.get_mut("input").and_then(|v| v.as_array_mut()) else {
        tracing::warn!("Responses request body has no input array for raw passthrough");
        return;
    };

    for override_item in item_overrides {
        match input.get_mut(override_item.input_index) {
            Some(slot) => *slot = override_item.wire.clone(),
            None => tracing::warn!(
                input_index = override_item.input_index,
                "Responses raw item override no longer matches serialized input"
            ),
        }
    }

    for override_content in content_overrides {
        let Some(message) = input.get_mut(override_content.input_index) else {
            tracing::warn!(
                input_index = override_content.input_index,
                "Responses raw content override has no serialized input item"
            );
            continue;
        };
        let Some(content) = message.get_mut("content").and_then(|v| v.as_array_mut()) else {
            tracing::warn!(
                input_index = override_content.input_index,
                "Responses raw content override target is not structured content"
            );
            continue;
        };
        match content.get_mut(override_content.content_index) {
            Some(slot) => *slot = override_content.wire.clone(),
            None => tracing::warn!(
                input_index = override_content.input_index,
                content_index = override_content.content_index,
                "Responses raw content override no longer matches serialized content"
            ),
        }
    }
}

/// Inject the `type: "reasoning_text"` discriminator the API requires.
/// `async-openai`'s `ReasoningTextContent` has no `type` field, so it
/// serializes to `{"text": ...}` and the API answers 400. Delete this once
/// upstream grows the field.
pub fn patch_reasoning_text_types(body: &mut serde_json::Value) {
    let Some(input) = body.get_mut("input").and_then(|v| v.as_array_mut()) else {
        return;
    };
    for item in input.iter_mut() {
        if item.get("type").and_then(|t| t.as_str()) != Some("reasoning") {
            continue;
        }
        let Some(content) = item.get_mut("content").and_then(|c| c.as_array_mut()) else {
            continue;
        };
        for c in content.iter_mut() {
            if let Some(obj) = c.as_object_mut() {
                obj.entry("type")
                    .or_insert_with(|| serde_json::Value::String("reasoning_text".into()));
            }
        }
    }
}

fn conversation_item_to_input_items(
    item: &ConversationItem,
    supports_vision: bool,
) -> Vec<rs::InputItem> {
    match item {
        ConversationItem::System(s) => {
            vec![rs::InputItem::EasyMessage(rs::EasyInputMessage {
                r#type: rs::MessageType::Message,
                role: rs::Role::System,
                content: rs::EasyInputContent::Text(s.content.as_ref().to_owned()),
            })]
        }
        ConversationItem::User(u) => {
            let content = content_parts_to_easy_input_content(&u.content, supports_vision);
            vec![rs::InputItem::EasyMessage(rs::EasyInputMessage {
                r#type: rs::MessageType::Message,
                role: rs::Role::User,
                content,
            })]
        }
        ConversationItem::Reasoning(r) => {
            // `status` is output-only and rejected on input.
            let mut r = r.clone();
            r.status = None;
            vec![rs::InputItem::Item(rs::Item::Reasoning(r))]
        }
        ConversationItem::Assistant(a) => {
            let mut items = Vec::new();

            if !a.content.is_empty() {
                items.push(rs::InputItem::EasyMessage(rs::EasyInputMessage {
                    r#type: rs::MessageType::Message,
                    role: rs::Role::Assistant,
                    content: rs::EasyInputContent::Text(a.content.as_ref().to_owned()),
                }));
            }

            for tc in &a.tool_calls {
                let arguments = sanitize_tool_arguments(&tc.id, &tc.name, tc.arguments.clone());
                items.push(rs::InputItem::Item(rs::Item::FunctionCall(
                    rs::FunctionToolCall {
                        call_id: tc.id.as_ref().to_owned(),
                        name: tc.name.clone(),
                        arguments: arguments.as_ref().to_owned(),
                        id: None,
                        status: None,
                    },
                )));
            }

            items
        }
        ConversationItem::ToolResult(t) => {
            // Responses API `function_call_output` only accepts text content;
            // an InputImage block inside a tool output is rejected by strict
            // relays (HTTP 400). Tool results carrying image blocks (e.g.
            // read_file on an image) are collapsed to text — image pixels
            // reach the model through the user-message multimodal path
            // (@path refs / attachments) instead.
            let output = rs::FunctionCallOutput::Text(t.content.as_ref().to_owned());
            vec![rs::InputItem::Item(rs::Item::FunctionCallOutput(
                rs::FunctionCallOutputItemParam {
                    call_id: t.tool_call_id.clone(),
                    output,
                    id: None,
                    status: None,
                },
            ))]
        }
        ConversationItem::BackendToolCall(b) => {
            vec![match &b.kind {
                BackendToolKind::WebSearch(ws) => {
                    rs::InputItem::Item(rs::Item::WebSearchCall(ws.clone()))
                }
                BackendToolKind::XSearch(ct) => {
                    rs::InputItem::Item(rs::Item::CustomToolCall(ct.clone()))
                }
                BackendToolKind::CodeInterpreter(ci) => {
                    rs::InputItem::Item(rs::Item::CodeInterpreterCall(ci.clone()))
                }
                // Replay the retained wire object. `rs::Item` covers every
                // `OutputItem` type the API can send back as input, so the
                // common case parses and round-trips byte for byte.
                BackendToolKind::Other(o) => {
                    let wire = serde_json::Value::Object(o.wire.clone());
                    match serde_json::from_value::<rs::Item>(wire) {
                        Ok(item) => rs::InputItem::Item(item),
                        // Not expressible as an input item — a vendor type, or
                        // an output-only shape like `compaction`. Send an
                        // assistant text marker instead: it keeps the turn
                        // ordered and tells the model something happened,
                        // whereas an item the endpoint rejects fails the whole
                        // request with a 400.
                        Err(_) => {
                            let kind = o.item_type().unwrap_or("unknown");
                            rs::InputItem::EasyMessage(rs::EasyInputMessage {
                                r#type: rs::MessageType::default(),
                                role: rs::Role::Assistant,
                                content: rs::EasyInputContent::Text(format!(
                                    "[backend {kind} omitted: not replayable as input]"
                                )),
                            })
                        }
                    }
                }
            }]
        }
    }
}

fn content_parts_to_easy_input_content(
    parts: &[ContentPart],
    supports_vision: bool,
) -> rs::EasyInputContent {
    if parts.len() == 1
        && let ContentPart::Text { text } = &parts[0]
    {
        return rs::EasyInputContent::Text(text.as_ref().to_owned());
    }

    let had_images = parts
        .iter()
        .any(|part| matches!(part, ContentPart::Image { .. }));
    let items: Vec<rs::InputContent> = parts
        .iter()
        .filter_map(|part| match part {
            ContentPart::Text { text } => Some(rs::InputContent::InputText(rs::InputTextContent {
                text: text.as_ref().to_owned(),
            })),
            ContentPart::Image { url } if supports_vision => {
                Some(rs::InputContent::InputImage(rs::InputImageContent {
                    image_url: Some(url.as_ref().to_owned()),
                    file_id: None,
                    detail: rs::ImageDetail::default(),
                }))
            }
            // Non-vision model: drop image pixels so the endpoint never sees
            // an image input variant it rejects.
            ContentPart::Image { .. } => None,
            // Replay a provider-specific part only when it belongs to this wire
            // format; `rs::InputContent` is a closed enum, so anything else
            // becomes a visible marker instead of vanishing.
            ContentPart::Opaque { provider, wire } => Some(opaque_responses_input(*provider, wire)),
        })
        .collect();

    if items.is_empty() && had_images {
        // The message was only images — keep a text marker so the model
        // knows an image was dropped instead of sending empty content.
        return rs::EasyInputContent::Text(
            "[image removed: the current model does not support vision]".to_owned(),
        );
    }

    rs::EasyInputContent::ContentList(items)
}

/// Client function tools plus backend-hosted tools. On a name collision the
/// hosted tool wins, because sending both is rejected as a duplicate.
fn build_responses_tools(req: &ConversationRequest) -> Vec<rs::Tool> {
    let mut tools: Vec<rs::Tool> = req
        .tools
        .iter()
        .filter(|t| {
            let collides = req.hosted_tools.iter().any(|h| h.wire_name() == t.name);
            if collides {
                tracing::warn!(
                    tool = %t.name,
                    "dropping function tool that collides with a backend-hosted tool"
                );
            }
            !collides
        })
        .map(|t| {
            rs::Tool::Function(rs::FunctionTool {
                name: t.name.clone(),
                description: t.description.clone(),
                parameters: Some(t.parameters.clone()),
                strict: None,
            })
        })
        .collect();

    for hosted in &req.hosted_tools {
        match hosted {
            HostedTool::WebSearch { options } => {
                // An empty allowlist is unbounded, so it emits no filter.
                let filters = options
                    .as_ref()
                    .and_then(|o| o.allowed_domains.as_deref())
                    .filter(|domains| !domains.is_empty())
                    .map(|domains| rs::WebSearchToolFilters {
                        allowed_domains: Some(domains.to_vec()),
                    });
                tools.push(rs::Tool::WebSearch(rs::WebSearchTool {
                    filters,
                    ..Default::default()
                }));
            }
            // XSearch is xAI-specific — not in async_openai's rs::Tool enum.
            // Injected as raw JSON by the sampler client after serialization.
            HostedTool::XSearch { .. } => {}
        }
    }

    tools
}

/// Hosted tools with no `rs::Tool` variant. The sampler client splices these
/// into the serialized `tools` array.
pub fn extra_tool_entries(hosted_tools: &[HostedTool]) -> Vec<serde_json::Value> {
    let mut entries = Vec::new();
    for tool in hosted_tools {
        match tool {
            // WebSearch ships natively (rs::Tool::WebSearch), so no JSON entry here.
            HostedTool::WebSearch { .. } => {}
            HostedTool::XSearch { options } => {
                entries.push(match options {
                    Some(o) => o.to_tool_entry(),
                    None => XSearchOptions::default().to_tool_entry(),
                });
            }
        }
    }
    entries
}
