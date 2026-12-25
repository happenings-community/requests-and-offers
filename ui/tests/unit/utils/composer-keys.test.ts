import { describe, it, expect } from 'vitest';
import { isSendKey } from '$lib/utils/composer-keys';

const press = (over: Partial<KeyboardEvent> = {}) =>
  ({ key: 'Enter', shiftKey: false, altKey: false, isComposing: false, ...over }) as KeyboardEvent;

describe('isSendKey', () => {
  it('is Enter, with or without Ctrl or Cmd', () => {
    expect(isSendKey(press())).toBe(true);
    expect(isSendKey(press({ ctrlKey: true }))).toBe(true);
    expect(isSendKey(press({ metaKey: true }))).toBe(true);
  });

  it('is not Shift+Enter, which makes a new line, nor Alt+Enter', () => {
    expect(isSendKey(press({ shiftKey: true }))).toBe(false);
    expect(isSendKey(press({ altKey: true }))).toBe(false);
  });

  it('is not the Enter that confirms a word in an input method', () => {
    expect(isSendKey(press({ isComposing: true }))).toBe(false);
    expect(isSendKey(press({ keyCode: 229 })), 'as Safari reports it').toBe(false);
  });

  it('is no other key', () => {
    expect(isSendKey(press({ key: 'a' }))).toBe(false);
  });
});
