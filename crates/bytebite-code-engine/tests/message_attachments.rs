use async_trait::async_trait;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use bytebite_code_contracts::{
    AttachedMessageTarget, Command, HistoryReadErrorCode, HistoryTextWindow, HistoryWindow,
    MessageAttachment, ModelInfo, ModelSelection, ProviderAvailability, ProviderCapabilities,
    ProviderCommand, ProviderCommandKind, ProviderCommandSource, Setting, SkillSelection,
    StorageFault, TurnStatus,
};
use bytebite_code_engine::Engine;
use bytebite_code_provider::{
    Provider, ProviderDescriptor, RuntimeRegistry,
    attached_input::PreparedAttachment,
    protocol::{Outcome, ProviderEvent},
};
use bytebite_code_provider_test_support::execution::StartRequest;
use lopdf::{
    Document, Object, Stream,
    content::{Content, Operation},
    dictionary,
};
use std::{
    fs,
    io::{Cursor, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tempfile::TempDir;
use tokio::{
    sync::Notify,
    time::{sleep, timeout},
};

struct Peer {
    accepts_attachments: Arc<AtomicBool>,
    requests: Arc<Mutex<Vec<StartRequest>>>,
    finish: Arc<Notify>,
    requires_setup: bool,
}

impl Default for Peer {
    fn default() -> Self {
        Self {
            accepts_attachments: Arc::new(AtomicBool::new(true)),
            requests: Arc::default(),
            finish: Arc::default(),
            requires_setup: false,
        }
    }
}

#[async_trait]
impl Provider for Peer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(Self {
            accepts_attachments: self.accepts_attachments.clone(),
            requests: self.requests.clone(),
            finish: self.finish.clone(),
            requires_setup: self.requires_setup,
        })
    }

    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "Scripted attachment provider".into(),
            requires_setup: self.requires_setup,
            runtime_mode: "scripted".into(),
            capabilities: ProviderCapabilities {
                attachments: self.accepts_attachments.load(Ordering::Relaxed),
                continuation: true,
                steering: true,
                image_steering: Some(true),
                ..Default::default()
            },
        }
    }

    fn lists_commands(&self) -> bool {
        self.requires_setup
    }

    async fn read_command_catalog(
        &self,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
        _: bytebite_code_provider::catalog_cancel::CatalogCancel,
    ) -> Result<Vec<ProviderCommand>, String> {
        Ok(vec![ProviderCommand {
            kind: ProviderCommandKind::Skill,
            name: "review".into(),
            description: None,
            argument_hint: None,
            source: ProviderCommandSource::Project,
            plugin: None,
            skill_path: Some("/skills/review/SKILL.md".into()),
            user_invocation_only: false,
        }])
    }

    async fn inspect(
        &self,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        Ok(ProviderAvailability {
            executable: "scripted peer".into(),
            title_unavailable_reason: None,
            version: "1".into(),
            compatibility: Default::default(),
            models: vec![ModelInfo {
                id: "default".into(),
                label: "default".into(),
                efforts: vec!["medium".into()],
                default_effort: "medium".into(),
                is_default: true,
                modes: vec![],
                source: None,
            }],
        })
    }

    async fn open_runtime(
        &self,
        launch: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        Ok(
            bytebite_code_provider_test_support::execution::scripted_runtime(
                launch,
                move |request, mut controls, events| async move {
                    let first = request.conversation_reference.is_none();
                    self.requests.lock().unwrap().push(request);
                    if first {
                        events
                            .send(ProviderEvent::ConversationConfirmed {
                                reference: "original conversation".into(),
                            })
                            .unwrap();
                    }
                    let _ = events.send(ProviderEvent::SteeringReady);
                    tokio::select! {
                        _ = self.finish.notified() => {
                            let _ = events.send(ProviderEvent::Terminal { outcome: Outcome::Completed });
                        }
                        control = controls.recv() => {
                            if let Some(bytebite_code_provider::ProviderControl::Steer { attachments, skills, permit, .. }) = control {
                                if self.requires_setup {
                                    assert_eq!(skills[0].path.as_deref(), Some("/skills/review/SKILL.md"));
                                }
                                assert!(matches!(attachments.as_slice(), [PreparedAttachment::Image { bytes, .. }] if bytes == &png()));
                                assert!(permit.try_submit());
                                // The provider exits after writing, before acknowledging the image.
                                let _ = events.send(ProviderEvent::Terminal { outcome: Outcome::Completed });
                            }
                        }
                    }
                    Ok(())
                },
            ),
        )
    }
}

fn open(folder: &Path, peer: Arc<Peer>) -> Engine {
    Engine::open(folder.into(), peer, folder.join("store"))
}

fn attach(engine: &Engine, session: Option<&str>, name: &str, bytes: &[u8]) -> MessageAttachment {
    engine
        .prepare_message_attachment_bytes(session, name, &STANDARD.encode(bytes))
        .unwrap()
}

fn attached(id: &str, target: AttachedMessageTarget, attachments: &[MessageAttachment]) -> Command {
    Command::SubmitAttachedMessage {
        skills: None,
        command_id: id.into(),
        target,
        text: String::new(),
        attachment_ids: attachments
            .iter()
            .map(|attachment| attachment.id.clone())
            .collect(),
    }
}

async fn wait(mut test: impl FnMut() -> bool) {
    timeout(Duration::from_secs(6), async {
        while !test() {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("Engine did not reach the expected state");
}

fn pdf(text: Option<&str>) -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let pages = doc.new_object_id();
    let font =
        doc.add_object(dictionary! {"Type"=>"Font", "Subtype"=>"Type1", "BaseFont"=>"Helvetica"});
    let resources = doc.add_object(dictionary! {"Font"=>dictionary! {"F1"=>font}});
    let ops = text
        .map(|text| {
            vec![
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec!["F1".into(), 12.into()]),
                Operation::new("Td", vec![25.into(), 100.into()]),
                Operation::new("Tj", vec![Object::string_literal(text)]),
                Operation::new("ET", vec![]),
            ]
        })
        .unwrap_or_default();
    let content = doc.add_object(Stream::new(
        dictionary! {},
        Content { operations: ops }.encode().unwrap(),
    ));
    let page = doc.add_object(dictionary! {"Type"=>"Page","Parent"=>pages,"Contents"=>content});
    doc.objects.insert(
        pages,
        dictionary! {
            "Type"=>"Pages","Kids"=>vec![page.into()],"Count"=>1,
            "Resources"=>resources,"MediaBox"=>vec![0.into(),0.into(),200.into(),200.into()]
        }
        .into(),
    );
    let catalog = doc.add_object(dictionary! {"Type"=>"Catalog","Pages"=>pages});
    doc.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

fn docx() -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file(
        "word/document.xml",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>DOCX payload &amp; examples</w:t></w:r></w:p></w:body></w:document>"#).unwrap();
    zip.finish().unwrap().into_inner()
}

fn png() -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    image::DynamicImage::new_rgba8(1, 1)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}

#[tokio::test]
async fn originals_and_prepared_content_are_claimed_once_and_reopen_with_the_message() {
    let folder = TempDir::new().unwrap();
    let peer = Arc::new(Peer::default());
    let engine = open(folder.path(), peer.clone());
    let original = folder.path().join("content.rs");
    fs::write(&original, "fn attachment() {}").unwrap();
    let code = engine
        .prepare_message_attachment_file(None, "content.rs", fs::File::open(&original).unwrap())
        .unwrap();
    fs::remove_file(original).unwrap();
    let pdf = attach(&engine, None, "report.pdf", &pdf(Some("PDF payload")));
    let docx = attach(&engine, None, "notes.docx", &docx());
    let original_png = png();
    let image = attach(&engine, None, "snapshot.png", &original_png);
    let discarded = attach(&engine, None, "draft.txt", b"abandoned");

    let invalid = engine.dispatch(Command::SubmitAttachedMessage {
        skills: None,
        command_id: "unfinished".into(),
        target: AttachedMessageTarget::Draft {
            expected_draft_revision: None,
        },
        text: "Keep this draft".into(),
        attachment_ids: vec![code.id.clone(), "preparation-in-flight".into()],
    });
    assert!(!invalid.accepted);
    assert!(engine.subscribe().snapshot.sessions.is_empty());
    assert!(peer.requests.lock().unwrap().is_empty());
    assert!(engine.read_draft_attachment(None, &code.id).is_ok());

    let selected = vec![code, pdf, docx, image.clone()];
    let command = attached(
        "send",
        AttachedMessageTarget::Draft {
            expected_draft_revision: None,
        },
        &selected,
    );
    let receipt = engine.dispatch(command.clone());
    assert!(receipt.accepted, "{receipt:?}");
    assert_eq!(engine.dispatch(command.clone()), receipt);
    let session = receipt.session_id.as_deref().unwrap();
    assert_eq!(
        engine.read_session_control(session).unwrap().summary.title,
        "content.rs"
    );
    wait(|| peer.requests.lock().unwrap().len() == 1).await;
    {
        let requests = peer.requests.lock().unwrap();
        let request = &requests[0];
        assert!(request.text.is_empty());
        assert_eq!(request.attachments.len(), 4);
        let document = |index: usize| match &request.attachments[index] {
            PreparedAttachment::File { name, path, .. } => (name.as_str(), path.as_path()),
            PreparedAttachment::Image { .. } => panic!("attachment {index} is not a file"),
        };
        assert_eq!(document(0).0, "content.rs");
        assert_eq!(
            fs::read_to_string(document(0).1).unwrap(),
            "fn attachment() {}"
        );
        assert_eq!(document(1).0, "report.pdf");
        assert!(document(1).1.is_file());
        assert_eq!(document(2).0, "notes.docx");
        assert!(document(2).1.is_file());
        match &request.attachments[3] {
            PreparedAttachment::Image {
                name,
                path,
                mime_type,
                bytes,
            } => {
                assert_eq!(name, "snapshot.png");
                assert!(path.is_file());
                assert_eq!(mime_type, "image/png");
                assert_eq!(bytes, &original_png);
            }
            PreparedAttachment::File { .. } => panic!("attachment 3 is not an image"),
        }
    }
    wait(|| {
        engine
            .read_session_control(session)
            .unwrap()
            .summary
            .provider_conversation_reference
            .is_some()
    })
    .await;
    let message = engine
        .read_session_control(session)
        .unwrap()
        .latest_turn
        .unwrap()
        .user_message
        .unwrap();
    let page = engine.session_attachments(session, 0).unwrap();
    assert_eq!(page.total as usize, selected.len());
    assert!(
        page.entries
            .iter()
            .all(|(item, file)| item == &message.id && selected.contains(file))
    );
    assert_eq!(
        engine.session_attachments(session, 1).unwrap().entries,
        page.entries[1..]
    );
    assert_eq!(
        engine
            .session_attachments("different-session", 0)
            .unwrap()
            .total,
        0
    );
    assert_eq!(message.attachments.as_deref(), Some(selected.as_slice()));
    assert!(engine.read_draft_attachment(None, &image.id).is_err());
    assert!(
        engine
            .read_message_attachment("different-session", &message.id, &image.id)
            .is_err()
    );
    assert!(
        engine
            .read_message_attachment(session, "different-item", &image.id)
            .is_err()
    );

    engine.shutdown().await;
    drop(engine);
    let engine = open(folder.path(), peer.clone());
    assert_eq!(engine.dispatch(command), receipt);
    let page = engine
        .read_session_history(session, HistoryWindow::Latest)
        .unwrap();
    assert_eq!(
        page.entries[0]
            .user_message
            .as_ref()
            .unwrap()
            .attachments
            .as_deref(),
        Some(selected.as_slice())
    );
    let saved = engine
        .read_message_attachment(session, &message.id, &image.id)
        .unwrap();
    assert_eq!(STANDARD.decode(saved.data_base64).unwrap(), original_png);
    assert!(engine.read_draft_attachment(None, &discarded.id).is_err());
    assert_eq!(peer.requests.lock().unwrap().len(), 1);
    let followup = attach(
        &engine,
        Some(session),
        "followup.txt",
        b"follow-up attachment",
    );
    let receipt = engine.dispatch(attached(
        "followup",
        AttachedMessageTarget::Session {
            session_id: session.into(),
        },
        std::slice::from_ref(&followup),
    ));
    assert!(receipt.accepted, "{receipt:?}");
    wait(|| peer.requests.lock().unwrap().len() == 2).await;
    assert_eq!(
        peer.requests.lock().unwrap()[1]
            .conversation_reference
            .as_deref(),
        Some("original conversation")
    );
    engine.shutdown().await;
}

async fn queued_photo(engine: &Engine, skill: bool) -> (Command, MessageAttachment) {
    let first = engine.dispatch(Command::StartSession {
        command_id: "first".into(),
        text: "first".into(),
        expected_draft_revision: None,
    });
    let session = first.session_id.unwrap();
    let summary = || engine.read_session_control(&session).unwrap().summary;
    wait(|| summary().steerable_turn_id.is_some()).await;
    let image = attach(engine, Some(&session), "photo.png", &png());
    let queued = engine.dispatch(Command::SubmitAttachedMessage {
        command_id: "queue".into(),
        target: AttachedMessageTarget::Queue {
            session_id: session.clone(),
            model_selection: summary().latest_model_selection,
            stopping_turn_id: None,
        },
        text: String::new(),
        attachment_ids: vec![image.id.clone()],
        skills: skill.then(|| {
            vec![SkillSelection {
                provider_instance: summary().provider_instance,
                workspace: summary().workspace,
                name: "review".into(),
                path: None,
                source: ProviderCommandSource::Project,
                user_invocation_only: false,
            }]
        }),
    });
    assert!(queued.accepted, "{queued:?}");
    (
        Command::SteerQueuedMessage {
            command_id: "promote".into(),
            session_id: session.clone(),
            expected_turn_id: first.turn_id.unwrap(),
            expected_provider_instance: summary().provider_instance,
            message_id: summary().queue.entries[0].id.clone(),
        },
        image,
    )
}

#[test]
fn interrupted_queued_photo_belongs_to_the_recovered_notice_after_another_commit() {
    let folder = TempDir::new().unwrap();
    let runtime = || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
    };
    let (session, image) = runtime().block_on(async {
        let engine = open(folder.path(), Arc::new(Peer::default()));
        let (command, image) = queued_photo(&engine, false).await;
        let receipt = engine.dispatch(command);
        assert!(receipt.accepted, "{receipt:?}");
        let session = engine.subscribe().snapshot.sessions[0].clone();
        assert_eq!(
            session.latest_steer.unwrap().status,
            bytebite_code_contracts::SteerStatus::Submitting
        );
        // Drop the runtime without yielding to the provider or calling shutdown.
        (session.id, image)
    });
    runtime().block_on(async {
        let engine = open(folder.path(), Arc::new(Peer::default()));
        let summary = engine.read_session_control(&session).unwrap().summary;
        assert!(summary.queue.entries.is_empty());
        let notice = summary.latest_steer.unwrap();
        assert_eq!(
            notice.status,
            bytebite_code_contracts::SteerStatus::Uncertain
        );
        let read = || {
            let saved = engine
                .read_message_attachment(&session, &notice.item_id, &image.id)
                .unwrap();
            assert_eq!(STANDARD.decode(saved.data_base64).unwrap(), png());
        };
        read();
        let rename = engine.dispatch(Command::RenameSession {
            command_id: "rename".into(),
            session_id: session.clone(),
            title: "Recovered".into(),
        });
        assert!(rename.accepted, "{rename:?}");
        read();
        engine.shutdown().await;
    });
}

#[tokio::test]
async fn queued_photo_steer_reads_a_missing_skill_catalog_before_retry() {
    let folder = TempDir::new().unwrap();
    let engine = open(
        folder.path(),
        Arc::new(Peer {
            requires_setup: true,
            ..Default::default()
        }),
    );
    engine.start_provider_checks();
    wait(|| {
        engine
            .subscribe()
            .snapshot
            .provider_checks
            .iter()
            .any(|check| check.availability.is_some())
    })
    .await;
    let (mut command, _) = queued_photo(&engine, true).await;
    let reading = engine.dispatch(command.clone());
    assert!(
        !reading.accepted
            && reading
                .error
                .as_deref()
                .is_some_and(|error| error.contains("Steer again")),
        "{reading:?}"
    );
    wait(|| {
        engine
            .subscribe()
            .snapshot
            .command_catalogs
            .iter()
            .any(|catalog| !catalog.entries.is_empty())
    })
    .await;
    let Command::SteerQueuedMessage { command_id, .. } = &mut command else {
        unreachable!()
    };
    *command_id = "retry".into();
    let receipt = engine.dispatch(command);
    assert!(receipt.accepted, "{receipt:?}");
    wait(|| {
        engine.subscribe().snapshot.sessions[0]
            .queue
            .entries
            .is_empty()
    })
    .await;
    engine.shutdown().await;
}

#[tokio::test]
async fn uncertain_image_only_steer_survives_reopen_without_replay() {
    let folder = TempDir::new().unwrap();
    let peer = Arc::new(Peer::default());
    let engine = open(folder.path(), peer.clone());
    let (command, image) = queued_photo(&engine, false).await;
    let session_id = engine.subscribe().snapshot.sessions[0].id.clone();
    let session = session_id.as_str();
    let summary = || engine.read_session_control(session).unwrap().summary;
    let receipt = engine.dispatch(command.clone());
    assert!(receipt.accepted, "{receipt:?}");
    wait(|| {
        summary()
            .latest_steer
            .is_some_and(|s| s.status == bytebite_code_contracts::SteerStatus::Uncertain)
    })
    .await;
    let item = summary().latest_steer.unwrap().item_id;
    assert!(summary().queue.entries.is_empty());
    engine.shutdown().await;
    drop(engine);
    let engine = open(folder.path(), peer.clone());
    assert!(engine.dispatch(command).accepted);
    let saved = engine
        .read_message_attachment(session, &item, &image.id)
        .unwrap();
    assert_eq!(STANDARD.decode(saved.data_base64).unwrap(), png());
    assert!(
        engine
            .read_session_control(session)
            .unwrap()
            .summary
            .queue
            .entries
            .is_empty()
    );
    assert_eq!(peer.requests.lock().unwrap().len(), 1);
    engine.shutdown().await;
}

#[tokio::test]
async fn queued_attachment_holds_then_transfers_to_a_followup_in_the_original_session() {
    let folder = TempDir::new().unwrap();
    let peer = Arc::new(Peer::default());
    let engine = open(folder.path(), peer.clone());
    let first = engine.dispatch(Command::StartSession {
        command_id: "first".into(),
        text: "first".into(),
        expected_draft_revision: None,
    });
    let session = first.session_id.as_deref().unwrap();
    wait(|| {
        engine
            .read_session_control(session)
            .unwrap()
            .summary
            .provider_conversation_reference
            .is_some()
    })
    .await;
    let attachment = attach(
        &engine,
        Some(session),
        "queued.txt",
        b"original queued input",
    );
    let wrong = engine.dispatch(attached(
        "other draft",
        AttachedMessageTarget::Draft {
            expected_draft_revision: None,
        },
        std::slice::from_ref(&attachment),
    ));
    assert!(!wrong.accepted);
    let model_selection = engine
        .read_session_control(session)
        .unwrap()
        .summary
        .latest_model_selection;
    let stale = engine.dispatch(attached(
        "delayed from a previous Stop",
        AttachedMessageTarget::Queue {
            stopping_turn_id: Some("older-turn".into()),
            session_id: session.into(),
            model_selection: model_selection.clone(),
        },
        std::slice::from_ref(&attachment),
    ));
    assert!(!stale.accepted);
    assert!(
        engine
            .read_draft_attachment(Some(session), &attachment.id)
            .is_ok()
    );
    let mut queued = attached(
        "queue",
        AttachedMessageTarget::Queue {
            stopping_turn_id: None,
            session_id: session.into(),
            model_selection,
        },
        std::slice::from_ref(&attachment),
    );
    let Command::SubmitAttachedMessage { text, .. } = &mut queued else {
        unreachable!();
    };
    *text = "Text that steering must not send without its attachment".into();
    assert_eq!(engine.check_attachment_delivery(&queued).unwrap(), None);
    let queued_receipt = engine.dispatch(queued.clone());
    assert!(queued_receipt.accepted, "{queued_receipt:?}");
    let unrecorded = attached(
        "unrecorded",
        AttachedMessageTarget::Session {
            session_id: session.into(),
        },
        std::slice::from_ref(&attachment),
    );
    assert!(engine.check_attachment_delivery(&unrecorded).is_err());
    let summary = engine.read_session_control(session).unwrap().summary;
    let entry = summary.queue.entries.first().unwrap();
    assert_eq!(
        entry.attachments.as_deref(),
        Some(std::slice::from_ref(&attachment))
    );
    assert!(
        engine
            .read_draft_attachment(Some(session), &attachment.id)
            .is_err()
    );
    let entry = entry.id.clone();

    let turn_id = first.turn_id.unwrap();
    wait(|| {
        engine
            .read_session_control(session)
            .unwrap()
            .summary
            .steerable_turn_id
            .as_deref()
            == Some(turn_id.as_str())
    })
    .await;
    let steer = engine.dispatch(Command::SteerQueuedMessage {
        command_id: "try to steer attachments".into(),
        session_id: session.into(),
        expected_turn_id: turn_id,
        expected_provider_instance: summary.provider_instance,
        message_id: entry.clone(),
    });
    assert!(!steer.accepted, "{steer:?}");
    assert!(steer.error.unwrap().contains("remain queued"));
    let summary = engine.read_session_control(session).unwrap().summary;
    assert!(summary.latest_steer.is_none());
    assert_eq!(summary.queue.entries.len(), 1);
    assert_eq!(summary.queue.entries[0].id, entry);
    assert_eq!(
        summary.queue.entries[0].attachments.as_deref(),
        Some(std::slice::from_ref(&attachment))
    );
    assert_eq!(
        STANDARD
            .decode(
                engine
                    .read_queued_attachment(session, &entry, &attachment.id)
                    .unwrap()
                    .data_base64
            )
            .unwrap(),
        b"original queued input"
    );

    peer.accepts_attachments.store(false, Ordering::Relaxed);
    peer.finish.notify_one();
    wait(|| {
        engine
            .read_session_control(session)
            .unwrap()
            .summary
            .queue
            .paused
    })
    .await;
    let summary = engine.read_session_control(session).unwrap().summary;
    assert!(
        summary
            .queue
            .pause_reason
            .unwrap()
            .contains("cannot send the queued attachments")
    );
    assert_eq!(peer.requests.lock().unwrap().len(), 1);
    engine.shutdown().await;
    drop(engine);

    let engine = open(folder.path(), peer.clone());
    assert_eq!(engine.dispatch(queued), queued_receipt);
    let saved = engine
        .read_queued_attachment(session, &entry, &attachment.id)
        .unwrap();
    assert_eq!(
        STANDARD.decode(saved.data_base64).unwrap(),
        b"original queued input"
    );
    peer.accepts_attachments.store(true, Ordering::Relaxed);
    assert!(
        engine
            .dispatch(Command::ResumeQueue {
                command_id: "resume capable".into(),
                session_id: session.into()
            })
            .accepted
    );
    wait(|| peer.requests.lock().unwrap().len() == 2).await;
    let message = engine
        .read_session_control(session)
        .unwrap()
        .latest_turn
        .unwrap();
    assert_eq!(message.status, TurnStatus::Working);
    let user_message = message.user_message.unwrap();
    assert_eq!(user_message.attachments.unwrap(), vec![attachment.clone()]);
    assert!(
        engine
            .read_queued_attachment(session, &entry, &attachment.id)
            .is_err()
    );
    let saved = engine
        .read_message_attachment(session, &user_message.id, &attachment.id)
        .unwrap();
    assert_eq!(
        STANDARD.decode(saved.data_base64).unwrap(),
        b"original queued input"
    );
    assert_eq!(
        peer.requests.lock().unwrap()[1]
            .conversation_reference
            .as_deref(),
        Some("original conversation")
    );
    engine.shutdown().await;
}

#[test]
fn accepts_general_files_large_text_and_downscales_oversized_images() {
    let folder = TempDir::new().unwrap();
    let peer = Arc::new(Peer::default());
    let engine = open(folder.path(), peer);
    for (format, name, mime) in [
        (image::ImageFormat::Gif, "animated.gif", "image/gif"),
        (image::ImageFormat::Jpeg, "photo.jpg", "image/jpeg"),
        (image::ImageFormat::WebP, "image.webp", "image/webp"),
    ] {
        let mut input = Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(1, 1)
            .write_to(&mut input, format)
            .unwrap();
        assert_eq!(
            attach(&engine, None, name, &input.into_inner()).mime_type,
            mime
        );
    }
    // Large screenshots (e.g. > 2000px edge) are downscaled instead of rejected.
    let mut wide = Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(2400, 1200)
        .write_to(&mut wide, image::ImageFormat::Png)
        .unwrap();
    let resized = engine
        .prepare_message_attachment(None, "retina.png", wide.into_inner())
        .unwrap();
    assert_eq!(
        resized.kind,
        bytebite_code_contracts::MessageAttachmentKind::Image
    );
    let saved_image = engine.read_draft_attachment(None, &resized.id).unwrap();
    let decoded =
        image::load_from_memory(&STANDARD.decode(&saved_image.data_base64).unwrap()).unwrap();
    assert!(decoded.width().max(decoded.height()) <= 2000);

    // Spreadsheets, scanned PDFs, large UTF-8 text, ANSI logs and arbitrary binaries are accepted.
    for (name, bytes) in [
        ("spreadsheet.csv", b"x,y\n1,2\n".to_vec()),
        ("workbook.xlsx", b"PK\x03\x04binary-xlsx".to_vec()),
        ("scanned.pdf", pdf(None)),
        ("large.txt", vec![b'a'; 256 * 1024]),
        ("terminal.log", b"\x1b[32mPASS\x1b[0m\n".to_vec()),
        ("binary.bin", vec![0x00, 0xff, 0x01, 0x02]),
    ] {
        assert!(
            engine
                .prepare_message_attachment_bytes(None, name, &STANDARD.encode(bytes))
                .is_ok(),
            "{name} should be accepted"
        );
    }

    // Invalid names remain rejected.
    assert!(
        engine
            .prepare_message_attachment_bytes(None, "../escape.txt", &STANDARD.encode(b"x"))
            .is_err()
    );
}

#[tokio::test]
async fn checking_attachment_delivery_never_starts_work_or_mistakes_deletion_for_an_unsent_draft() {
    let folder = TempDir::new().unwrap();
    let peer = Arc::new(Peer::default());
    let engine = open(folder.path(), peer.clone());
    let note = attach(&engine, None, "note.txt", b"original");
    let draft = AttachedMessageTarget::Draft {
        expected_draft_revision: None,
    };
    let send = attached("send", draft, std::slice::from_ref(&note));
    assert_eq!(engine.check_attachment_delivery(&send).unwrap(), None);
    assert!(engine.subscribe().snapshot.sessions.is_empty());

    let receipt = engine.dispatch(send.clone());
    assert!(receipt.accepted, "{receipt:?}");
    let session = receipt.session_id.clone().unwrap();
    assert!(engine.session_is_active(&session).unwrap());
    assert_eq!(
        engine.check_attachment_delivery(&send).unwrap(),
        Some(receipt)
    );
    let other = attach(&engine, Some(&session), "other.txt", b"edited");
    let mixed = attached(
        "edited",
        AttachedMessageTarget::Session {
            session_id: session.clone(),
        },
        &[other, note],
    );
    assert!(engine.check_attachment_delivery(&mixed).is_err());

    wait(|| peer.requests.lock().unwrap().len() == 1).await;
    settle(&engine, &peer, &session).await;
    wait(|| {
        !engine
            .read_session_control(&session)
            .unwrap()
            .runtime_present
    })
    .await;
    let deleted = engine.dispatch(Command::DeleteSession {
        command_id: "delete".into(),
        session_id: session.clone(),
        remove_worktree: false,
    });
    assert!(deleted.accepted, "{deleted:?}");
    assert!(!engine.session_is_active(&session).unwrap());
    assert!(engine.check_attachment_delivery(&send).is_err());
    assert!(engine.subscribe().snapshot.sessions.is_empty());
    assert_eq!(peer.requests.lock().unwrap().len(), 1);
    engine.shutdown().await;
}

#[tokio::test]
async fn receipt_write_failure_rolls_back_the_message_and_attachment_claim() {
    let folder = TempDir::new().unwrap();
    let peer = Arc::new(Peer::default());
    let engine = open(folder.path(), peer.clone());
    let original = attach(&engine, None, "safe.txt", b"staged before write failure");
    let db = rusqlite::Connection::open(folder.path().join("store/history.sqlite3")).unwrap();
    db.execute_batch(
        "CREATE TRIGGER fail_attachment_receipt BEFORE INSERT ON receipts
         BEGIN SELECT RAISE(ABORT,'fixture receipt write failure'); END;",
    )
    .unwrap();
    let command = attached(
        "save",
        AttachedMessageTarget::Draft {
            expected_draft_revision: None,
        },
        std::slice::from_ref(&original),
    );
    let refused = engine.dispatch(command.clone());
    assert!(!refused.accepted);
    assert!(engine.check_attachment_delivery(&command).is_err());
    assert!(peer.requests.lock().unwrap().is_empty());
    let state: (bool, bool, bool) = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sessions),
                EXISTS(SELECT 1 FROM receipts),
                EXISTS(SELECT 1 FROM message_attachments WHERE id=?1 AND session_id IS NULL AND item_id IS NULL)",
        [&original.id], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?))
    ).unwrap();
    assert_eq!(state, (false, false, true));
    engine.shutdown().await;
}

#[tokio::test]
async fn attached_first_message_is_refused_after_its_draft_moves() {
    let folder = TempDir::new().unwrap();
    let other = TempDir::new().unwrap();
    let peer = Arc::new(Peer {
        requires_setup: true,
        ..Peer::default()
    });
    let engine = open(folder.path(), peer.clone());
    let draft = || engine.subscribe().snapshot.draft.unwrap();
    engine.start_provider_checks();
    wait(|| draft().selection.is_some()).await;
    let attachment = attach(&engine, None, "note.txt", b"draft attachment");
    let read = draft().work_mode_revision;
    let moved = engine.dispatch(Command::Configure {
        command_id: "elsewhere".into(),
        workspace: other.path().to_string_lossy().into(),
        project_id: None,
        model: None,
        effort: None,
        modes: vec![],
        provider_instance: None,
    });
    assert!(moved.accepted, "{moved:?}");
    wait(|| draft().selection.is_some()).await;
    assert_ne!(draft().work_mode_revision, read);
    let send = |command_id: &str, revision: String| {
        engine.dispatch(attached(
            command_id,
            AttachedMessageTarget::Draft {
                expected_draft_revision: Some(revision),
            },
            std::slice::from_ref(&attachment),
        ))
    };

    let stale = send("stale", read);
    assert!(!stale.accepted);
    assert_eq!(
        stale.error.as_deref(),
        Some(
            "The draft changed before this message was sent. Send it again from the current draft."
        )
    );
    assert!(engine.subscribe().snapshot.sessions.is_empty());
    assert!(peer.requests.lock().unwrap().is_empty());
    assert!(engine.read_draft_attachment(None, &attachment.id).is_ok());

    let current = send("current", draft().work_mode_revision);
    assert!(current.accepted, "{current:?}");
    wait(|| peer.requests.lock().unwrap().len() == 1).await;
    engine.shutdown().await;
}

#[tokio::test]
async fn a_sent_file_is_copied_to_its_session_draft_and_sent_again() {
    let folder = TempDir::new().unwrap();
    let peer = Arc::new(Peer::default());
    let engine = open(folder.path(), peer.clone());
    let sent = attach(&engine, None, "note.txt", b"evidence");
    let draft = || AttachedMessageTarget::Draft {
        expected_draft_revision: None,
    };
    let first = engine.dispatch(attached("first", draft(), std::slice::from_ref(&sent)));
    let session = first.session_id.unwrap();
    wait(|| peer.requests.lock().unwrap().len() == 1).await;
    settle(&engine, &peer, &session).await;
    let item = engine
        .read_session_control(&session)
        .unwrap()
        .latest_turn
        .unwrap()
        .user_message
        .unwrap()
        .id;
    let other = attach(&engine, None, "other.txt", b"other");
    let elsewhere = engine
        .dispatch(attached("other", draft(), &[other]))
        .session_id
        .unwrap();
    wait(|| peer.requests.lock().unwrap().len() == 2).await;

    // Only the exact Session, message and file open it.
    for (session, item, id) in [
        (elsewhere.as_str(), item.as_str(), sent.id.as_str()),
        (session.as_str(), "another-item", sent.id.as_str()),
        (session.as_str(), item.as_str(), "another-file"),
    ] {
        assert!(engine.prepare_saved_attachment(session, item, id).is_err());
    }

    let copy = engine
        .prepare_saved_attachment(&session, &item, &sent.id)
        .unwrap();
    assert_ne!(copy.id, sent.id);
    assert_eq!((copy.name.as_str(), copy.size_bytes), ("note.txt", 8));
    let again = engine.dispatch(attached(
        "again",
        AttachedMessageTarget::Session {
            session_id: session.clone(),
        },
        std::slice::from_ref(&copy),
    ));
    assert!(again.accepted, "{again:?}");
    wait(|| peer.requests.lock().unwrap().len() == 3).await;
    match &peer.requests.lock().unwrap()[2].attachments[0] {
        PreparedAttachment::File { path, .. } => assert_eq!(fs::read(path).unwrap(), b"evidence"),
        PreparedAttachment::Image { .. } => panic!("the copy is not a file"),
    }
    assert!(
        engine
            .read_message_attachment(&session, &item, &sent.id)
            .is_ok(),
        "the first message keeps its own file"
    );
    engine.shutdown().await;
}

async fn settle(engine: &Engine, peer: &Peer, session: &str) {
    wait(|| {
        peer.finish.notify_one();
        engine
            .read_session_control(session)
            .unwrap()
            .summary
            .latest_turn_status
            == TurnStatus::Completed
    })
    .await;
}

#[tokio::test]
async fn saved_history_stays_readable_and_navigable_after_a_refused_settings_write() {
    let folder = TempDir::new().unwrap();
    let peer = Arc::new(Peer::default());
    let engine = open(folder.path(), peer.clone());
    let start = |command_id: &str, text: &str, attachment: &MessageAttachment| {
        let receipt = engine.dispatch(Command::SubmitAttachedMessage {
            skills: None,
            command_id: command_id.into(),
            target: AttachedMessageTarget::Draft {
                expected_draft_revision: None,
            },
            text: text.into(),
            attachment_ids: vec![attachment.id.clone()],
        });
        assert!(receipt.accepted, "{receipt:?}");
        receipt.session_id.unwrap()
    };
    let a = start(
        "start-a",
        "Session A body",
        &attach(&engine, None, "a.txt", b"first"),
    );
    settle(&engine, &peer, &a).await;
    let b_file = attach(&engine, None, "b.txt", b"saved attachment for B");
    let b = start("start-b", "Session B body", &b_file);
    settle(&engine, &peer, &b).await;
    for command in [
        Command::MarkSession {
            command_id: "mark-b".into(),
            session_id: b.clone(),
            unread: true,
        },
        Command::SelectSession {
            command_id: "select-a".into(),
            session_id: Some(a.clone()),
        },
    ] {
        assert!(engine.dispatch(command).accepted);
    }

    let db = rusqlite::Connection::open(folder.path().join("store/history.sqlite3")).unwrap();
    db.execute_batch(
        "CREATE TRIGGER fail_settings_receipt BEFORE INSERT ON receipts WHEN NEW.command_id='fault'
         BEGIN SELECT RAISE(ABORT,'fixture settings write failure'); END;",
    )
    .unwrap();
    let fault = engine.dispatch(Command::SaveSetting {
        command_id: "fault".into(),
        setting: Setting {
            key: "fixture".into(),
            value: serde_json::json!(true),
        },
    });
    assert!(!fault.accepted);
    let storage_error = || engine.subscribe().snapshot.storage.unwrap().error;
    let write_error = storage_error().expect("the write fault is exposed");
    let storage_fault = || engine.subscribe().snapshot.storage.unwrap().fault;
    assert_eq!(storage_fault(), Some(StorageFault::WriteFailed));
    let stored = |sql: &str, session: &str| -> i64 {
        db.query_row(sql, [session], |row| row.get(0)).unwrap()
    };
    let receipts = stored("SELECT count(*) FROM receipts WHERE ?1=?1", "");

    // Navigation is read-only: accepted, with nothing persisted.
    let selected = engine.dispatch(Command::SelectSession {
        command_id: "select-b".into(),
        session_id: Some(b.clone()),
    });
    assert!(selected.accepted, "{selected:?}");
    assert_eq!(selected.session_id.as_deref(), Some(b.as_str()));
    assert_eq!(
        stored("SELECT count(*) FROM receipts WHERE ?1=?1", ""),
        receipts
    );
    assert_eq!(
        stored(
            "SELECT json_extract(payload,'$.unread') FROM sessions WHERE id=?1",
            &b
        ),
        1
    );
    assert!(engine.read_session_control(&b).unwrap().summary.unread);
    assert!(
        !engine
            .dispatch(Command::SelectSession {
                command_id: "select-missing".into(),
                session_id: Some("missing".into()),
            })
            .accepted
    );

    // Committed history, a message body and a saved attachment remain readable.
    let page = engine
        .read_session_history(&b, HistoryWindow::Latest)
        .unwrap();
    let message = page.entries[0].user_message.as_ref().unwrap();
    let body = engine
        .read_history_text(&b, message.text.text_ref.clone(), HistoryTextWindow::Head)
        .unwrap();
    assert_eq!(body.text, "Session B body");
    let saved = engine
        .read_message_attachment(&b, &message.id, &b_file.id)
        .unwrap();
    assert_eq!(
        STANDARD.decode(saved.data_base64).unwrap(),
        b"saved attachment for B"
    );

    // New work, answers and writes stay refused.
    let requests = peer.requests.lock().unwrap().len();
    for command in [
        Command::SendMessage {
            command_id: "send-b".into(),
            session_id: b.clone(),
            text: "new work".into(),
        },
        Command::QueueMessage {
            stopping_turn_id: None,
            command_id: "queue-b".into(),
            session_id: b.clone(),
            text: "queued work".into(),
            model_selection: ModelSelection {
                provider: "default".into(),
                model: "default".into(),
                effort: None,
                modes: vec![],
            },
        },
        Command::MarkSession {
            command_id: "read-b".into(),
            session_id: b.clone(),
            unread: false,
        },
    ] {
        assert!(!engine.dispatch(command).accepted);
    }
    assert!(attach_result(&engine, &b).is_err());
    assert_eq!(peer.requests.lock().unwrap().len(), requests);
    assert_eq!(
        stored("SELECT count(*) FROM receipts WHERE ?1=?1", ""),
        receipts
    );

    // A genuine read failure still reports its data as unreadable and keeps the
    // write error; the store then serves no more history, as on healthy storage.
    db.execute(
        "UPDATE paging_items SET header=json_set(header,'$.text.preview','forged') WHERE session_id=?1",
        [&a],
    )
    .unwrap();
    assert_eq!(
        engine
            .read_session_history(&a, HistoryWindow::Latest)
            .unwrap_err()
            .code,
        HistoryReadErrorCode::StorageUnavailable
    );
    assert_eq!(storage_error().as_deref(), Some(write_error.as_str()));
    assert_eq!(storage_fault(), Some(StorageFault::Unreadable));
    assert!(
        engine
            .read_session_history(&b, HistoryWindow::Latest)
            .is_err()
    );
    assert!(
        engine
            .read_message_attachment(&b, &message.id, &b_file.id)
            .is_err()
    );
    assert!(
        !engine
            .dispatch(Command::SelectSession {
                command_id: "select-after-read".into(),
                session_id: Some(a.clone()),
            })
            .accepted
    );
    engine.shutdown().await;
}

fn attach_result(engine: &Engine, session: &str) -> Result<MessageAttachment, String> {
    engine.prepare_message_attachment_bytes(Some(session), "late.txt", &STANDARD.encode(b"late"))
}

#[test]
fn an_unreadable_store_keeps_its_own_error_and_refuses_navigation() {
    let folder = TempDir::new().unwrap();
    fs::create_dir_all(folder.path().join("store")).unwrap();
    fs::write(
        folder.path().join("store/history.sqlite3"),
        b"not a sqlite database at all, just bytes",
    )
    .unwrap();
    let engine = open(folder.path(), Arc::new(Peer::default()));
    let storage = engine.subscribe().snapshot.storage.unwrap();
    let error = storage.error.expect("the open failure is exposed");
    assert_eq!(storage.fault, Some(StorageFault::Unreadable));
    assert!(
        !engine
            .dispatch(Command::SelectSession {
                command_id: "select".into(),
                session_id: None,
            })
            .accepted
    );
    assert_eq!(
        engine
            .read_session_history("any", HistoryWindow::Latest)
            .unwrap_err()
            .code,
        HistoryReadErrorCode::StorageUnavailable
    );
    assert_eq!(
        engine
            .subscribe()
            .snapshot
            .storage
            .unwrap()
            .error
            .as_deref(),
        Some(error.as_str())
    );
    // Nothing replaced the user's file.
    assert_eq!(
        fs::read(folder.path().join("store/history.sqlite3")).unwrap(),
        b"not a sqlite database at all, just bytes"
    );
}

#[tokio::test]
async fn editing_a_queued_message_keeps_adds_and_drops_its_attachments_durably() {
    let folder = TempDir::new().unwrap();
    let peer = Arc::new(Peer::default());
    let engine = open(folder.path(), peer.clone());
    let first = engine.dispatch(Command::StartSession {
        command_id: "first".into(),
        text: "first".into(),
        expected_draft_revision: None,
    });
    let session = first.session_id.as_deref().unwrap();
    wait(|| {
        engine
            .read_session_control(session)
            .unwrap()
            .summary
            .provider_conversation_reference
            .is_some()
    })
    .await;
    let kept = attach(&engine, Some(session), "kept.txt", b"kept");
    let dropped = attach(&engine, Some(session), "dropped.txt", b"dropped");
    let model_selection = engine
        .read_session_control(session)
        .unwrap()
        .summary
        .latest_model_selection;
    let queued = engine.dispatch(attached(
        "queue",
        AttachedMessageTarget::Queue {
            stopping_turn_id: None,
            session_id: session.into(),
            model_selection,
        },
        &[kept.clone(), dropped.clone()],
    ));
    assert!(queued.accepted, "{queued:?}");
    let entry = engine
        .read_session_control(session)
        .unwrap()
        .summary
        .queue
        .entries[0]
        .id
        .clone();
    let added = attach(&engine, Some(session), "added.txt", b"added");
    let edit = |command: &str, ids: Vec<String>| {
        engine.dispatch(Command::EditQueuedMessage {
            skills: None,
            command_id: command.into(),
            session_id: session.into(),
            message_id: entry.clone(),
            text: "Use these files".into(),
            attachment_ids: ids,
        })
    };
    // An attachment of another message or draft cannot be taken over by an edit.
    let foreign = attach(&engine, None, "foreign.txt", b"foreign");
    assert!(!edit("foreign", vec![foreign.id.clone()]).accepted);
    let receipt = edit("edit", vec![added.id.clone(), kept.id.clone()]);
    assert!(receipt.accepted, "{receipt:?}");
    let check = |engine: &Engine| {
        let summary = engine.read_session_control(session).unwrap().summary;
        assert_eq!(summary.queue.entries[0].text, "Use these files");
        assert_eq!(
            summary.queue.entries[0].attachments.as_deref(),
            Some([added.clone(), kept.clone()].as_slice())
        );
        for (attachment, bytes) in [(&added, b"added".as_slice()), (&kept, b"kept".as_slice())] {
            let saved = engine
                .read_queued_attachment(session, &entry, &attachment.id)
                .unwrap();
            assert_eq!(STANDARD.decode(saved.data_base64).unwrap(), bytes);
        }
        assert!(
            engine
                .read_queued_attachment(session, &entry, &dropped.id)
                .is_err()
        );
        assert!(
            engine
                .read_draft_attachment(Some(session), &added.id)
                .is_err(),
            "the added draft attachment now belongs to the queued message"
        );
    };
    check(&engine);
    engine.shutdown().await;
    drop(engine);
    let engine = open(folder.path(), peer.clone());
    check(&engine);
    fn saved_file(dir: &Path, id: &str) -> bool {
        std::fs::read_dir(dir).unwrap().flatten().any(|entry| {
            let path = entry.path();
            if path.is_dir() {
                saved_file(&path, id)
            } else {
                entry.file_name().to_string_lossy().starts_with(id)
            }
        })
    }
    assert!(saved_file(folder.path(), &kept.id));
    assert!(
        !saved_file(folder.path(), &dropped.id),
        "the dropped attachment's file is removed"
    );
    engine.shutdown().await;
}

/// A 1x1 PNG padded to the requested size with a private ancillary chunk.
fn padded_png(size: usize) -> Vec<u8> {
    let mut table = [0u32; 256];
    for (n, entry) in table.iter_mut().enumerate() {
        *entry = (0..8).fold(n as u32, |c, _| {
            if c & 1 == 1 {
                0xedb8_8320 ^ (c >> 1)
            } else {
                c >> 1
            }
        });
    }
    let base = png();
    let (head, end) = base.split_at(base.len() - 12);
    let data = vec![0u8; size - base.len() - 12];
    let mut chunk = b"ruSt".to_vec();
    chunk.extend_from_slice(&data);
    let crc = !chunk.iter().fold(!0u32, |c, &byte| {
        table[((c ^ u32::from(byte)) & 0xff) as usize] ^ (c >> 8)
    });
    let mut bytes = head.to_vec();
    bytes.extend_from_slice(&(data.len() as u32).to_be_bytes());
    bytes.extend_from_slice(&chunk);
    bytes.extend_from_slice(&crc.to_be_bytes());
    bytes.extend_from_slice(end);
    bytes
}

#[tokio::test]
async fn native_images_are_reencoded_before_base64_and_bounded_together() {
    let folder = TempDir::new().unwrap();
    let peer = Arc::new(Peer::default());
    let engine = open(folder.path(), peer.clone());
    let small = attach(&engine, None, "large.png", &padded_png(7 * 1024 * 1024));
    assert!(small.size_bytes < 1024);
    let bytes = padded_png(1536 * 1024);
    let mut images = (1..=4)
        .map(|n| attach(&engine, None, &format!("{n}.png"), &bytes))
        .collect::<Vec<_>>();
    images.push(small);
    let sent = engine.dispatch(attached(
        "batch",
        AttachedMessageTarget::Draft {
            expected_draft_revision: None,
        },
        &images,
    ));
    assert!(sent.accepted, "{sent:?}");
    wait(|| !peer.requests.lock().unwrap().is_empty()).await;
    {
        let requests = peer.requests.lock().unwrap();
        let delivered = &requests[0].attachments;
        assert_eq!(delivered.len(), images.len());
        let mut encoded = 0;
        for (saved, input) in images.iter().zip(delivered) {
            let PreparedAttachment::Image {
                name,
                path,
                mime_type,
                bytes: data,
            } = input
            else {
                panic!("missing image block");
            };
            assert_eq!(name, &saved.name);
            assert_eq!(image::guess_format(data).unwrap().to_mime_type(), mime_type);
            assert!(image::load_from_memory(data).is_ok());
            let original = fs::read(path).unwrap();
            if name == "large.png" {
                assert_eq!(data, &original);
            } else {
                assert_eq!(original, bytes);
            }
            encoded += STANDARD.encode(data).len();
        }
        assert!(encoded < bytebite_code_runtime::FRAME_LIMIT);
    }
    peer.finish.notify_one();
    engine.shutdown().await;
}

#[tokio::test]
async fn queued_images_fit_after_json_escaping_and_keep_their_saved_paths() {
    let folder = TempDir::new().unwrap();
    let peer = Arc::new(Peer::default());
    let engine = open(folder.path(), peer.clone());
    let first = engine.dispatch(Command::StartSession {
        command_id: "first".into(),
        text: "first".into(),
        expected_draft_revision: None,
    });
    let session = first.session_id.unwrap();
    wait(|| {
        engine
            .read_session_control(&session)
            .unwrap()
            .summary
            .steerable_turn_id
            .is_some()
    })
    .await;
    let original = padded_png(5 * 1024 * 1024);
    let image = attach(&engine, Some(&session), "queued.png", &original);
    let text = "\"".repeat(800 * 1024);
    let queued = engine.dispatch(Command::SubmitAttachedMessage {
        command_id: "queue".into(),
        target: AttachedMessageTarget::Queue {
            model_selection: engine
                .read_session_control(&session)
                .unwrap()
                .summary
                .latest_model_selection,
            session_id: session,
            stopping_turn_id: None,
        },
        skills: None,
        text: text.clone(),
        attachment_ids: vec![image.id],
    });
    assert!(queued.accepted, "{queued:?}");
    peer.finish.notify_one();
    wait(|| peer.requests.lock().unwrap().len() == 2).await;
    {
        let requests = peer.requests.lock().unwrap();
        let request = &requests[1];
        assert_eq!(request.text, text);
        let [PreparedAttachment::Image { path, bytes, .. }] = request.attachments.as_slice() else {
            panic!("missing queued image")
        };
        assert_eq!(fs::read(path).unwrap(), original);
        assert!(image::load_from_memory(bytes).is_ok());
        assert!(
            serde_json::to_vec(&request.text).unwrap().len() + STANDARD.encode(bytes).len()
                < bytebite_code_runtime::FRAME_LIMIT
        );
    }
    peer.finish.notify_one();
    engine.shutdown().await;
}

#[tokio::test]
async fn an_edit_that_would_carry_more_than_80_mib_of_images_is_refused_up_front() {
    let folder = TempDir::new().unwrap();
    let peer = Arc::new(Peer::default());
    let engine = open(folder.path(), peer.clone());
    let first = engine.dispatch(Command::StartSession {
        command_id: "first".into(),
        text: "first".into(),
        expected_draft_revision: None,
    });
    let session = first.session_id.as_deref().unwrap();
    wait(|| {
        engine
            .read_session_control(session)
            .unwrap()
            .summary
            .provider_conversation_reference
            .is_some()
    })
    .await;
    // Sixteen fit in queue storage. A seventeenth crosses the 80 MiB limit.
    let image = padded_png(5 * 1024 * 1024);
    let kept = attach(&engine, Some(session), "kept.png", &image);
    assert_eq!(kept.size_bytes as usize, image.len());
    let model_selection = engine
        .read_session_control(session)
        .unwrap()
        .summary
        .latest_model_selection;
    let queued = engine.dispatch(attached(
        "queue",
        AttachedMessageTarget::Queue {
            stopping_turn_id: None,
            session_id: session.into(),
            model_selection,
        },
        std::slice::from_ref(&kept),
    ));
    assert!(queued.accepted, "{queued:?}");
    let entry = engine
        .read_session_control(session)
        .unwrap()
        .summary
        .queue
        .entries[0]
        .id
        .clone();
    let added: Vec<_> = (0..16)
        .map(|n| attach(&engine, Some(session), &format!("added-{n}.png"), &image))
        .collect();
    let edit = |command: &str, added: &[MessageAttachment]| {
        engine.dispatch(Command::EditQueuedMessage {
            skills: None,
            command_id: command.into(),
            session_id: session.into(),
            message_id: entry.clone(),
            text: "Look at these".into(),
            attachment_ids: std::iter::once(&kept)
                .chain(added)
                .map(|attachment| attachment.id.clone())
                .collect(),
        })
    };
    let refused = edit("too-many", &added);
    assert!(!refused.accepted);
    assert_eq!(
        refused.error.as_deref(),
        Some("Attachments exceed the message limit of 80 MiB of images.")
    );
    let summary = engine.read_session_control(session).unwrap().summary;
    assert_eq!(
        summary.queue.entries[0].attachments.as_deref(),
        Some(std::slice::from_ref(&kept)),
        "the refused edit changed nothing"
    );
    assert!(
        engine
            .read_draft_attachment(Some(session), &added[0].id)
            .is_ok(),
        "the refused edit claimed none of the draft's images"
    );
    let accepted = edit("within", &added[..15]);
    assert!(accepted.accepted, "{accepted:?}");
    engine.shutdown().await;
}

#[tokio::test]
async fn restart_retries_only_the_removed_draft_copy_after_an_interrupted_unlink() {
    let folder = TempDir::new().unwrap();
    let peer = Arc::new(Peer::default());
    let engine = open(folder.path(), peer.clone());
    let sent = attach(&engine, None, "note.txt", b"evidence");
    let receipt = engine.dispatch(attached(
        "first",
        AttachedMessageTarget::Draft {
            expected_draft_revision: None,
        },
        std::slice::from_ref(&sent),
    ));
    let session = receipt.session_id.unwrap();
    wait(|| peer.requests.lock().unwrap().len() == 1).await;
    settle(&engine, &peer, &session).await;
    let item = engine
        .read_session_control(&session)
        .unwrap()
        .latest_turn
        .unwrap()
        .user_message
        .unwrap()
        .id;
    let copy = engine
        .prepare_saved_attachment(&session, &item, &sent.id)
        .unwrap();
    let directory = folder.path().join("store/attachments");
    let path = directory.join(format!("{}-note.txt", copy.id));
    let unrelated = directory.join(format!("{}-note.txt", uuid::Uuid::new_v4()));
    fs::write(&unrelated, b"untracked").unwrap();

    let resend = attached(
        "resend",
        AttachedMessageTarget::Session {
            session_id: session.clone(),
        },
        std::slice::from_ref(&copy),
    );
    assert_eq!(engine.check_attachment_delivery(&resend).unwrap(), None);
    // A directory blocks unlink even for privileged users. Restore the same
    // file only after shutdown, when the original removal can no longer retry.
    let parked = folder.path().join("parked");
    fs::rename(&path, &parked).unwrap();
    fs::create_dir(&path).unwrap();
    engine
        .remove_draft_attachment(Some(&session), &copy.id)
        .unwrap();
    assert!(engine.check_attachment_delivery(&resend).is_err());
    engine.shutdown().await;
    drop(engine);
    fs::remove_dir(&path).unwrap();
    fs::rename(&parked, &path).unwrap();

    for restart in 1..=2 {
        let reopened = open(folder.path(), peer.clone());
        assert!(reopened.check_attachment_delivery(&resend).is_err());
        let original = reopened
            .read_message_attachment(&session, &item, &sent.id)
            .unwrap();
        assert_eq!(STANDARD.decode(original.data_base64).unwrap(), b"evidence");
        assert_eq!(fs::read(&unrelated).unwrap(), b"untracked");
        if restart == 1 {
            assert!(!path.try_exists().unwrap(), "removed draft copy leaked");
            // A completed deletion must not run again against a reused name.
            fs::write(&path, b"replaced").unwrap();
        } else {
            assert_eq!(fs::read(&path).unwrap(), b"replaced");
        }
        reopened.shutdown().await;
    }
}

#[tokio::test]
async fn draft_removal_does_not_follow_a_redirected_store_or_delete_a_size_mismatch() {
    let folder = TempDir::new().unwrap();
    let peer = Arc::new(Peer::default());
    let engine = open(folder.path(), peer.clone());
    let draft = attach(&engine, None, "note.txt", b"original");
    let directory = folder.path().join("store/attachments");
    let moved = folder.path().join("moved");
    let name = format!("{}-note.txt", draft.id);
    fs::rename(&directory, &moved).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&moved, &directory).unwrap();
    #[cfg(windows)]
    junction::create(&moved, &directory);

    engine.remove_draft_attachment(None, &draft.id).unwrap();
    engine.shutdown().await;
    drop(engine);
    assert_eq!(fs::read(moved.join(&name)).unwrap(), b"original");
    #[cfg(unix)]
    fs::remove_file(&directory).unwrap();
    #[cfg(windows)]
    fs::remove_dir(&directory).unwrap();
    fs::create_dir(&directory).unwrap();
    let replacement = directory.join(name);
    fs::write(&replacement, b"someone else's data").unwrap();

    let reopened = open(folder.path(), peer);
    assert_eq!(fs::read(replacement).unwrap(), b"someone else's data");
    reopened.shutdown().await;
}

#[tokio::test]
async fn restart_reclaims_unpublished_attachment_writes() {
    let folder = TempDir::new().unwrap();
    let peer = Arc::new(Peer::default());
    let engine = open(folder.path(), peer.clone());
    engine.shutdown().await;
    drop(engine);
    // The process exited during a disk write, before the draft row existed.
    let pending = folder.path().join("store/attachments/.pending");
    fs::create_dir_all(&pending).unwrap();
    let interrupted = pending.join(uuid::Uuid::new_v4().to_string());
    fs::write(&interrupted, b"partial").unwrap();
    let reopened = open(folder.path(), peer);
    assert!(!interrupted.exists());
    let file = attach(&reopened, None, "fresh.txt", b"fresh");
    assert!(reopened.read_draft_attachment(None, &file.id).is_ok());
    reopened.shutdown().await;
}

#[cfg(windows)]
mod junction;

#[tokio::test]
async fn restart_reclaim_leaves_a_redirected_pending_directory_alone() {
    let folder = TempDir::new().unwrap();
    let outside = TempDir::new().unwrap();
    let peer = Arc::new(Peer::default());
    let engine = open(folder.path(), peer.clone());
    engine.shutdown().await;
    drop(engine);
    let kept = outside.path().join(uuid::Uuid::new_v4().to_string());
    fs::write(&kept, b"not ours").unwrap();
    fs::create_dir_all(folder.path().join("store/attachments")).unwrap();
    let pending = folder.path().join("store/attachments/.pending");
    #[cfg(unix)]
    std::os::unix::fs::symlink(outside.path(), &pending).unwrap();
    // A junction needs no symbolic-link privilege.
    #[cfg(windows)]
    junction::create(outside.path(), &pending);
    assert!(pending.join(kept.file_name().unwrap()).is_file());
    let reopened = open(folder.path(), peer);
    assert_eq!(fs::read(&kept).unwrap(), b"not ours");
    reopened.shutdown().await;
}

#[cfg(unix)]
#[tokio::test]
async fn preparation_refuses_a_redirected_attachment_directory() {
    let folder = TempDir::new().unwrap();
    let outside = TempDir::new().unwrap();
    let peer = Arc::new(Peer::default());
    let engine = open(folder.path(), peer);
    std::os::unix::fs::symlink(outside.path(), folder.path().join("store/attachments")).unwrap();
    assert!(
        engine
            .prepare_message_attachment_bytes(None, "file", "YQ==")
            .is_err()
    );
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    engine.shutdown().await;
}

#[tokio::test]
async fn legacy_attachment_restoration_requires_private_staging_and_preserves_existing_files() {
    let folder = TempDir::new().unwrap();
    let outside = TempDir::new().unwrap();
    let engine = open(folder.path(), Arc::new(Peer::default()));
    let body = b"original bytes";
    let staged = attach(&engine, None, "legacy.txt", body);
    let directory = folder.path().join("store/attachments");
    let path = directory.join(format!("{}-legacy.txt", staged.id));
    let db = rusqlite::Connection::open(folder.path().join("store/history.sqlite3")).unwrap();
    assert_eq!(
        db.execute(
            "UPDATE message_attachments SET original=?1 WHERE id=?2",
            rusqlite::params![body.as_slice(), staged.id],
        )
        .unwrap(),
        1
    );
    drop(db);
    fs::remove_file(&path).unwrap();
    let pending = directory.join(".pending");
    fs::remove_dir(&pending).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(outside.path(), &pending).unwrap();
    #[cfg(windows)]
    junction::create(outside.path(), &pending);

    assert!(engine.read_draft_attachment(None, &staged.id).is_err());
    assert!(!path.try_exists().unwrap());
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    #[cfg(unix)]
    fs::remove_file(&pending).unwrap();
    #[cfg(windows)]
    fs::remove_dir(&pending).unwrap();

    // A shorter file could belong to someone else. Never truncate or replace it.
    fs::write(&path, b"other").unwrap();
    assert!(engine.read_draft_attachment(None, &staged.id).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"other");
    fs::remove_file(&path).unwrap();
    let restored = engine.read_draft_attachment(None, &staged.id).unwrap();
    assert_eq!(STANDARD.decode(restored.data_base64).unwrap(), body);
    assert_eq!(fs::read(&path).unwrap(), body);
    assert_eq!(fs::read_dir(pending).unwrap().count(), 0);
    engine.shutdown().await;
}

#[tokio::test]
async fn legacy_attachment_metadata_distinguishes_invalid_storage_from_a_missing_draft() {
    let folder = TempDir::new().unwrap();
    let engine = open(folder.path(), Arc::new(Peer::default()));
    let staged = attach(&engine, None, "note.txt", b"draft");
    let missing = engine
        .draft_attachment_metadata(None, "absent")
        .unwrap_err();
    let db = rusqlite::Connection::open(folder.path().join("store/history.sqlite3")).unwrap();
    db.execute(
        "UPDATE message_attachments SET metadata=CAST(metadata AS BLOB) WHERE id=?1",
        [&staged.id],
    )
    .unwrap();
    drop(db);
    let damaged = engine
        .draft_attachment_metadata(None, &staged.id)
        .unwrap_err();
    assert_ne!(damaged, missing);
    engine.shutdown().await;
}
