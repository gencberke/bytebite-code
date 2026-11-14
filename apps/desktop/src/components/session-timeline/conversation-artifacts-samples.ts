import type { ConversationArtifactsView } from './conversation-artifacts-view'
import { plan, taskList } from './timeline-samples'

export const completedArtifacts: ConversationArtifactsView = {
  plan,
  tasks: { tasks: taskList.tasks.map((task) => ({ ...task, status: 'done' })) }
}
export const unavailableUsage: ConversationArtifactsView = {
  tasks: taskList,
  usageLabel: 'Usage not reported'
}
