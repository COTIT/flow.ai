"use client"

import { useTranslations } from "next-intl"
import { useFlowScenesList } from "@sayla/api-client/endpoints/flow-scenes"
import type { FlowScene } from "@sayla/api-client/model"
import { BUILT_IN, sceneLayout } from "./scenes"
import { useWorkspace } from "./use-scene-data"

export function useScenes() {
  const ws = useWorkspace()
  return useFlowScenesList(ws, {
    query: { enabled: !!ws, staleTime: Infinity },
  })
}

/** "Morning Pulse", or "Sales · This month" for a kept sales view. */
export function useSceneTitle() {
  const t = useTranslations("scenes")
  return (scene: FlowScene) => {
    const layout = sceneLayout(scene.scene)
    if ((BUILT_IN as readonly string[]).includes(scene.scene))
      return t(`scene.${layout}.title`)
    const period = scene.config.components.find((c) => c.period)?.period
    return layout === "sales" && period
      ? t("custom.sales", { period: t(`period.${period}`) })
      : t("custom.stock")
  }
}
