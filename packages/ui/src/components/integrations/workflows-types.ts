// Hand-typed mirror of docs/integrations/contracts.md §11.11 (WF-07 workflows).
// workflows-types.check.ts keeps each view assignable to its generated model.

export type WorkflowUserView = { user_id: string; name: string }

export type ValidationView = {
  ok: boolean
  errors: { step: string; code: string; message: string }[]
  steps: {
    step: string
    owner_system: string
    dangerous: boolean
    gate: string | null
    gate_passed: boolean
  }[]
}

/** One step of Spec v1 as drafted. */
export type SpecStepView = {
  key: string
  kind: string
  library?: string | null
  params?: { [key: string]: unknown }
  instructions?: string | null
  condition?: { left: string; op: string; right?: string | null } | null
}

export type WorkflowVersionView = {
  version: number
  spec_hash: string
  spec: { [key: string]: unknown }
  validation: ValidationView
  created_by: WorkflowUserView
  published_by: WorkflowUserView | null
  published_at: string | null
  created_at: string
}

export type WorkflowDefinitionView = {
  id: string
  key: string
  title: string
  status: string
  created_by: WorkflowUserView
  versions: WorkflowVersionView[]
  created_at: string
  updated_at: string
}

export type RunStepView = {
  step_no: number
  step_key: string
  capability_key: string | null
  status: string
  output: { [key: string]: unknown } | null
  due_at: string | null
  approval_request_id: string | null
  execution: {
    id: string
    status: string
    phase: string
    reason: string | null
    resolution: string | null
    error_class: string | null
    error_message: string | null
    target_ref: string | null
    verified: boolean
    updated_at: string
  } | null
  updated_at: string
}

export type WorkflowRunView = {
  id: string
  definition_id: string
  definition_title: string
  version: number
  trigger_ref: string
  correlation_id: string
  status: string
  current_step: number
  created_at: string
  updated_at: string
  steps: RunStepView[]
}

export type TestRunView = {
  steps: {
    step: string
    kind: string
    owner_system: string
    outcome: string
    data: { [key: string]: unknown } | null
  }[]
  writes: number
}

export type Translate = {
  (key: string, values?: Record<string, string | number>): string
  has?(key: string): boolean
}
