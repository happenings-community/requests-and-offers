/**
 * The keys of a chat box (#604).
 *
 * Enter sends, and so does Ctrl+Enter (Cmd+Enter on a Mac). Shift+Enter makes a new line.
 * An Enter that only confirms a word in an input method (Japanese, Chinese, Korean) belongs to
 * the input method, and never sends.
 */

type ComposerKeyEvent = Pick<KeyboardEvent, 'key' | 'shiftKey' | 'altKey' | 'isComposing'>;

/** True when this key press asks to send what is in the box. */
export function isSendKey(event: ComposerKeyEvent): boolean {
  return event.key === 'Enter' && !event.shiftKey && !event.altKey && !event.isComposing;
}
