/**
 * The keys of a chat box (#604).
 *
 * Enter sends, and so does Ctrl+Enter (Cmd+Enter on a Mac). Shift+Enter makes a new line.
 * An Enter that only confirms a word in an input method (Japanese, Chinese, Korean) belongs to
 * the input method, and never sends. Chromium marks that key `isComposing`; Safari reports it after
 * the composition has ended, with the key code 229 it gives every key the input method handled.
 */

/** What browsers report for a key the input method handled. */
const INPUT_METHOD_KEY = 229;

type ComposerKeyEvent = Pick<
  KeyboardEvent,
  'key' | 'keyCode' | 'shiftKey' | 'altKey' | 'isComposing'
>;

/** True when this key press asks to send what is in the box. */
export function isSendKey(event: ComposerKeyEvent): boolean {
  if (event.isComposing || event.keyCode === INPUT_METHOD_KEY) return false;
  return event.key === 'Enter' && !event.shiftKey && !event.altKey;
}
