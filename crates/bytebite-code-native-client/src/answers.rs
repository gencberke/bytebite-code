//! A local or remote answer must match the exact prompt on screen.
use bytebite_code_contracts::{ApprovalRequest, Question, QuestionAnswer, RequestStatus};

pub fn actionable(r: &ApprovalRequest) -> bool {
    r.status == RequestStatus::Pending
        && !r.uncertain
        && !r.response_submitted
        && r.selected_option.is_none()
        && r.question.as_ref().is_none_or(|q| q.answers.is_none())
}

/// Remote Agent applies additional per-answer limits before dispatch.
pub fn valid_answer(q: &Question, answer: &QuestionAnswer) -> bool {
    answer.text.len() <= 65_536 && answer.option_ids.len() <= 256 && valid_local_answer(q, answer)
}

pub fn valid_local_answer(q: &Question, answer: &QuestionAnswer) -> bool {
    let text = !answer.text.trim().is_empty();
    let count = answer.option_ids.len() + usize::from(text);
    q.id == answer.question_id
        && (q.optional || count > 0)
        && (q.multi_select || count <= 1)
        && (!text || q.allow_free_text)
        && match answer.option_ids.as_slice() {
            [] => true,
            [id] => q.options.iter().any(|o| &o.id == id),
            ids => {
                let mut remaining = ids.iter().collect::<std::collections::HashSet<_>>();
                if remaining.len() != ids.len() {
                    return false;
                }
                for option in &q.options {
                    remaining.remove(&option.id);
                }
                remaining.is_empty()
            }
        }
}

#[cfg(test)]
mod tests {
    use super::{Question, QuestionAnswer, valid_answer};
    use bytebite_code_contracts::QuestionOption;
    #[::core::prelude::v1::test]
    fn single_choice_and_text_cannot_be_submitted_together() {
        let mut q = Question {
            id: "q".into(),
            header: None,
            prompt: "Which?".into(),
            options: vec![QuestionOption {
                id: "one".into(),
                label: "First".into(),
                description: None,
            }],
            multi_select: false,
            allow_free_text: true,
            optional: false,
        };
        let mut a = QuestionAnswer {
            question_id: "q".into(),
            option_ids: vec!["one".into()],
            text: "other".into(),
        };
        assert!(!valid_answer(&q, &a));
        q.multi_select = true;
        assert!(valid_answer(&q, &a));
        a.option_ids.push("one".into());
        assert!(!valid_answer(&q, &a));
        a.option_ids = vec!["old".into()];
        assert!(!valid_answer(&q, &a));
    }
}
