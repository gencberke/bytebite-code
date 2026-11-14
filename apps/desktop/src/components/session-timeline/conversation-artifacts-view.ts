import type { PlanView, TaskListView } from './timeline-view'

export type ConversationArtifactsView = {
  plan?: PlanView
  tasks?: TaskListView
  usageLabel?: string
}
