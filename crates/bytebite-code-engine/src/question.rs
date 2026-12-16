use super::{Effect, Engine, State};
use bytebite_code_contracts::{
    CommandReceipt, EntityUpdate, Question, QuestionAnswer, RequestStatus, TurnStatus,
};
use bytebite_code_provider::{ProviderControl, ResponsePermit};
use std::collections::HashSet;

pub(super) fn valid_questions(questions: &[Question]) -> bool {
    let mut question_ids = HashSet::new();
    !questions.is_empty()
        && questions.iter().all(|question| {
            let mut choices = HashSet::new();
            !question.id.is_empty()
                && question_ids.insert(&question.id)
                && (!question.options.is_empty() || question.allow_free_text)
                && question
                    .options
                    .iter()
                    .all(|choice| !choice.id.is_empty() && choices.insert(&choice.id))
        })
}

pub(super) fn valid_answers(questions: &[Question], answers: &[QuestionAnswer]) -> bool {
    let mut seen = HashSet::new();
    let valid = answers.iter().all(|answer| {
        let Some(question) = questions.iter().find(|q| q.id == answer.question_id) else {
            return false;
        };
        let mut options = HashSet::new();
        let text = !answer.text.trim().is_empty();
        seen.insert(&answer.question_id)
            && (!text || question.allow_free_text)
            && answer.option_ids.iter().all(|id| {
                options.insert(id) && question.options.iter().any(|choice| choice.id == *id)
            })
            && (question.multi_select || answer.option_ids.len() + usize::from(text) <= 1)
            && (question.optional || !answer.option_ids.is_empty() || text)
    });
    valid && questions.iter().all(|q| q.optional || seen.contains(&q.id))
}

/// Whether an answer to a Request of `turn` still reaches its provider:
/// the runtime runs that Turn and still takes its controls. Once a Turn's
/// driver has ended, its controls are closed until the Turn's end is
/// recorded and expires the Request; an answer committed then would be
/// lost while it and its receipt read as given (sixth outside review).
fn response_path(state: &State, session_id: &str, turn: &str) -> bool {
    state
        .runtime_turn(session_id)
        .is_some_and(|active| active.id == turn && !active.controls.is_closed())
}

impl Engine {
    pub(super) fn answer_question(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        session_id: String,
        request_id: String,
        answers: Vec<QuestionAnswer>,
    ) -> Option<Effect> {
        let Some(session) = state.sessions.get(&session_id) else {
            receipt.error = Some("Session not found".into());
            return None;
        };
        let Some(mut request) = session
            .requests
            .get(&request_id)
            .and_then(|index| session.detail.requests.get(*index))
            .cloned()
        else {
            receipt.error = Some("Request not found".into());
            return None;
        };
        let Some(turn) = session
            .turns
            .get(&request.turn_id)
            .and_then(|index| session.detail.turns.get(*index))
        else {
            receipt.error = Some("Request is no longer answerable or already submitting".into());
            return None;
        };
        let Some(question) = request.question.as_mut() else {
            receipt.error = Some("This Request is not a question".into());
            return None;
        };
        if turn.status != TurnStatus::Working
            || request.status != RequestStatus::Pending
            || question.answers.is_some()
        {
            receipt.error = Some("Request is no longer answerable or already submitting".into());
            return None;
        }
        if !valid_answers(&question.questions, &answers) {
            receipt.error = Some("Invalid question answers".into());
            return None;
        }
        if !response_path(state, &session_id, &turn.id) {
            receipt.error = Some("Provider response path is gone".into());
            return None;
        }
        let permit = ResponsePermit::default();
        let control = ProviderControl::AnswerQuestion {
            reference: request.provider_reference.clone(),
            answers: answers.clone(),
            permit: permit.clone(),
        };
        question.answers = Some(answers);
        changes.push(EntityUpdate::RequestChanged {
            session_id: session_id.clone(),
            request,
        });
        receipt.accepted = true;
        receipt.session_id = Some(session_id.clone());
        receipt.turn_id = Some(turn.id.clone());
        Some(Effect::Answer {
            session_id,
            request_id,
            control,
            permit,
        })
    }

    /// Answer an approval Request with one of its options.
    pub(super) fn answer(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        session_id: String,
        request_id: String,
        option_id: String,
    ) -> Option<Effect> {
        let Some(session) = state.sessions.get(&session_id) else {
            receipt.error = Some("Session not found".into());
            return None;
        };
        let Some(mut request) = session
            .requests
            .get(&request_id)
            .and_then(|index| session.detail.requests.get(*index))
            .cloned()
        else {
            receipt.error = Some("Request not found".into());
            return None;
        };
        let Some(turn) = session
            .turns
            .get(&request.turn_id)
            .and_then(|index| session.detail.turns.get(*index))
        else {
            receipt.error = Some("This Turn no longer accepts answers".into());
            return None;
        };
        if turn.status != TurnStatus::Working {
            receipt.error = Some("This Turn no longer accepts answers".into());
            return None;
        }
        if request.question.is_some()
            || request.status != RequestStatus::Pending
            || request.selected_option.is_some()
        {
            receipt.error = Some("Request is no longer answerable or already submitting".into());
            return None;
        }
        if !request.options.iter().any(|o| o.id == option_id) {
            receipt.error = Some("Invalid approval choice".into());
            return None;
        }
        if !response_path(state, &session_id, &turn.id) {
            receipt.error = Some("Provider response path is gone".into());
            return None;
        }
        let permit = ResponsePermit::default();
        let control = ProviderControl::Answer {
            reference: request.provider_reference.clone(),
            option_id: option_id.clone(),
            permit: permit.clone(),
        };
        request.selected_option = Some(option_id);
        changes.push(EntityUpdate::RequestChanged {
            session_id: session_id.clone(),
            request,
        });
        receipt.accepted = true;
        receipt.session_id = Some(session_id.clone());
        receipt.turn_id = Some(turn.id.clone());
        Some(Effect::Answer {
            session_id,
            request_id,
            control,
            permit,
        })
    }
}
