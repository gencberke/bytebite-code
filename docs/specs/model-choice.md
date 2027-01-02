# Model, effort and modes

Status: agreed

[D-106](../decisions.md#d-106-the-model-picker-keeps-two-steps-and-draws-effort-as-a-current)
owns the choices. Project defaults and suggestions are in
[New session preferences](projects-and-sessions.md#new-session-preferences),
availability in [provider checks](provider-checks.md).

## Purpose

Choose the model, its effort and the modes that spend more of the allowance, and
keep models that are not wanted out of the choices.

## Picker

- It opens on the effort of the model in use. The model's name leads to the
  list, and choosing a model leads to its effort. A model with nothing to set
  opens on the list.
- The list holds every provider's models under their providers, with search.
  A provider that cannot be used says why in place of its models. A started
  Session lists its own provider alone
  ([D-6](../decisions.md#d-6-sessions-stay-with-their-provider)).
- The provider column stands outside the card's left edge while the list shows,
  if there is more than one provider to choose from. Its filters stack and are
  kept when the picker opens again.
- Effort is a slider without a handle. Each other level is a dot, and the
  current moves only for a moment after a change. Arrow keys work on it with a
  visible focus ring.

## Modes that cost more

| Choice | Offered | Sent as |
| --- | --- | --- |
| Ultracode | Claude models with Extra high effort, when Claude Code reports workflows as available | Claude Code's Ultracode setting |
| Fast | Codex models that report the priority service tier | The priority tier. Off names the standard tier, so a user's own Codex setting does not decide. |
| Persistent (∞) | Codex models that report it as an effort | The effort value |

Claude's own Fast mode is not offered. Ultracode and Fast are words with a plus
or a check, and a tooltip names the cost. All three are off in every new
Session, including one from a fork, a side chat, an import or an agent. They are
not remembered with a model's last effort, and changing the model turns them
off. An agent cannot ask for Persistent. An unknown mode from a newer app
version reads as off.

## Hidden models

- Providers in Settings says how many models an account shows and leads to its
  page. There each source lists its models with checkboxes, search and All,
  Shown or Hidden. With more than 80 models the sources start folded.
- Show all and Hide all act on the models listed at that moment.
- The app saves what is hidden, per account, so a new model shows by itself.
  A source hidden whole also hides its new models.
- A hidden model leaves the pickers, here and on a paired device, the app's own
  default and the models an agent is offered. An agent that names it, or would
  inherit it, is refused with the reason. If every model is hidden, the picker
  says so, and a draft still starts with the last or default model.
- Work that already uses a hidden model goes on.

## Acceptance

Turn on Ultracode, Fast and Persistent, then start a new Session, a fork and an
agent's Session and check that each starts without them. Hide a model and a
whole source, add a model to that source, and check the picker and an agent's
request.
