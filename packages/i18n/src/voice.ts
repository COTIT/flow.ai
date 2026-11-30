import en from "../messages/voice/en.json"
import nl from "../messages/voice/nl.json"
import sw from "../messages/voice/sw.json"
import helpEn from "../messages/voice/help/en.json"
import helpNl from "../messages/voice/help/nl.json"
import helpSw from "../messages/voice/help/sw.json"

/** The voice assistant's texts. Only apps that host it (Office, Flow) add them to their messages. */
export const voiceMessages = { en, nl, sw }

/** How-to help the assistant speaks (`help: <question>` discovery); topics in @verzo/voice/lib/help. */
export const voiceHelp = { en: helpEn, nl: helpNl, sw: helpSw }
