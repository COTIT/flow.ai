"use client"

import { Component, lazy, Suspense } from "react"
import { Skeleton } from "@sayla/ui/components/skeleton"
import { useTranslations } from "next-intl"

import { Button } from "@sayla/ui/components/button"
import { Notice } from "@sayla/ui/components/notice"
import { ScreenError } from "@/components/screen-error"
import { isLoadFailure } from "@/lib/load-failure"

// Next caches failed route imports. Keep the boundary in the mounted shell and
// create a fresh lazy import on each visit or retry, without losing the call.
function freshScene() {
  return lazy(async () => ({
    default: (await import("./scene-view")).SceneView,
  }))
}

export class SceneEntry extends Component<{ sceneKey: string }> {
  state = { error: null as Error | null, Scene: freshScene() }

  static getDerivedStateFromError(error: Error) {
    return { error }
  }

  retry = () => this.setState({ error: null, Scene: freshScene() })

  render() {
    const { error, Scene } = this.state
    if (error) return <SceneError error={error} reset={this.retry} />
    return (
      <Suspense fallback={<Skeleton className="h-40 w-full rounded-2xl" />}>
        <Scene sceneKey={this.props.sceneKey} />
      </Suspense>
    )
  }
}

function SceneError({ error, reset }: { error: Error; reset: () => void }) {
  const t = useTranslations("scenes")
  if (isLoadFailure(error))
    return <ScreenError error={error} reset={reset} retryLoad={reset} />
  return (
    <Notice
      variant="error"
      title={t("sceneError")}
      action={
        <Button variant="outline" size="sm" onClick={reset}>
          {t("retry")}
        </Button>
      }
    />
  )
}
