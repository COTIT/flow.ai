import { useVoice } from "@sayla/voice/components/provider"
import { useFlow } from "@/lib/flow-store"

/** Presentation only. Showing the transcript never switches transports or starts another call. */
export function useCallView() {
  const voice = useVoice()
  const transcriptOpen = useFlow((s) => s.transcriptOpen)
  const calling =
    voice.upgrading || (!voice.textOnly && (voice.connected || voice.starting))
  const hidden = calling && !transcriptOpen
  const compact =
    !!voice.review ||
    !!voice.questions ||
    (!hidden && (calling || voice.messages.length > 0))
  return { calling, hidden, compact }
}
