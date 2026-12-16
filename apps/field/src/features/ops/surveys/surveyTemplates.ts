import type { QuestionRequest } from '@sayla/api-client/model'
import i18n from '@/i18n'

export const templateNames = ['before', 'after', 'community'] as const

// Keep the same prompts and answer types across both training rounds.
const shared = ['dry', 'moisture', 'difficulty'] as const
const prompts = {
  before: [...shared, 'learn'],
  after: [...shared, 'used'],
  community: ['access', 'barrier', 'improve'],
} as const

export function surveyTemplate(name: string) {
  const key = templateNames.find(candidate => candidate === name)
  if (!key) return
  const en = i18n.getFixedT('en', 'common', 'surveyAdmin.templates')
  const sw = i18n.getFixedT('sw', 'common', 'surveyAdmin.templates')
  const questions: QuestionRequest[] = prompts[key].map((prompt, index) => ({
    position: index + 1,
    kind: prompt === 'dry' || prompt === 'moisture' || prompt === 'access' ? 'yes_no' : 'text',
    prompt_en: en(prompt),
    prompt_sw: sw(prompt),
    required: prompt === 'dry' || prompt === 'moisture',
  }))
  const draft = [
    en('draft'), sw('draft'), '', en(key), sw(key),
    ...(key === 'community' ? ['', en('downloadOnly'), sw('downloadOnly')] : []),
    ...questions.flatMap(q => [
      '', `${q.position}. ${q.prompt_en} ${q.kind === 'yes_no' ? en('yesNo') : ''}`.trimEnd(),
      `${q.prompt_sw} ${q.kind === 'yes_no' ? sw('yesNo') : ''}`.trimEnd(),
    ]),
  ].join('\n')
  return { key, title_en: en(key), title_sw: sw(key), questions, draft }
}
