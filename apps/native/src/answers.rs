//! A local or remote answer must match the exact prompt on screen.
use bytebite_code_contracts::{ApprovalRequest, Question, QuestionAnswer, RequestStatus};

pub fn actionable(r: &ApprovalRequest) -> bool {
    r.status == RequestStatus::Pending
        && !r.uncertain
        && !r.response_submitted
        && r.selected_option.is_none()
        && r.question.as_ref().is_none_or(|q| q.answers.is_none())
}

pub fn valid_answer(q: &Question, answer: &QuestionAnswer) -> bool {
    let text = !answer.text.trim().is_empty();
    let count = answer.option_ids.len() + usize::from(text);
    q.id == answer.question_id
        && (q.optional || count > 0)
        && (q.multi_select || count <= 1)
        && (!text || q.allow_free_text)
        && answer.text.len() <= 65536
        && answer.option_ids.len() <= 256
        && answer.option_ids.iter().enumerate().all(|(index, id)| {
            !answer.option_ids[..index].contains(id) && q.options.iter().any(|o| &o.id == id)
        })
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
