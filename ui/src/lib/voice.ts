/**
 * Pure state machine for Right Ctrl dictation (double-tap hands-free toggle & hold push-to-talk)
 * and live streaming text merge (`prefix + committed + interim + suffix`).
 */

export type DictationMode = 'idle' | 'ptt' | 'hands-free';

export interface DictationAnchor {
  prefix: string;
  suffix: string;
  committed: string;
  interim: string;
}

export function createDictationAnchor(fullText: string, selStart: number, selEnd: number): DictationAnchor {
  const s = Math.max(0, Math.min(selStart, fullText.length));
  const e = Math.max(s, Math.min(selEnd, fullText.length));
  return {
    prefix: fullText.slice(0, s),
    suffix: fullText.slice(e),
    committed: '',
    interim: '',
  };
}

function joinWithSpace(a: string, b: string): string {
  const left = a;
  const right = b.trim();
  if (!right) return left;
  if (!left) return right;
  if (/\s$/.test(left)) return `${left}${right}`;
  return `${left} ${right}`;
}

/** Merge committed + interim text cleanly into the original composer text without duplication. */
export function renderDictationText(anchor: DictationAnchor): { text: string; caret: number } {
  const spoken = joinWithSpace(anchor.committed, anchor.interim);
  let before = anchor.prefix;
  if (spoken) {
    before = joinWithSpace(anchor.prefix, spoken);
  }
  const caret = before.length;
  if (!anchor.suffix) {
    return { text: before, caret };
  }
  const needsGap = Boolean(spoken) && !/\s$/.test(before) && !/^\s/.test(anchor.suffix);
  const full = needsGap ? `${before} ${anchor.suffix}` : `${before}${anchor.suffix}`;
  return { text: full, caret };
}

export function applyVoicePartial(anchor: DictationAnchor, partialText: string): DictationAnchor {
  return {
    ...anchor,
    interim: partialText.trim(),
  };
}

export function applyVoiceFinal(anchor: DictationAnchor, finalText: string): DictationAnchor {
  const clean = finalText.trim();
  if (!clean) {
    return { ...anchor, interim: '' };
  }
  return {
    ...anchor,
    committed: joinWithSpace(anchor.committed, clean),
    interim: '',
  };
}

export interface RightCtrlCallbacks {
  onStart: (mode: 'ptt' | 'hands-free') => void;
  onStop: () => void;
}

export interface RightCtrlOptions {
  /** Hold threshold in ms before activating Push-to-Talk (default 260ms). */
  holdMs?: number;
  /** Max gap in ms between two taps for Double-Tap hands-free toggle (default 350ms). */
  doubleTapMs?: number;
  /** KeyboardEvent.code to track (default `'ControlRight'`; macOS uses `'AltRight'`). */
  hotkeyCode?: string;
}

/**
 * Tracks dictation hotkey (`ControlRight` on Windows/Linux, `AltRight` on macOS) keydown/keyup events:
 * - Hold >= `holdMs` (with no other key pressed): enters Push-to-Talk (`ptt`) until keyup.
 * - Double-tap (2 quick taps within `doubleTapMs`): enters `hands-free` toggle mode.
 * - Single tap while in `hands-free` mode: stops dictation.
 * - Any other key pressed while hotkey is down cancels PTT/double-tap so combos never trigger mic.
 */
export class RightCtrlController {
  private holdMs: number;
  private doubleTapMs: number;
  private hotkeyCode: string;
  private cb: RightCtrlCallbacks;

  mode: DictationMode = 'idle';
  private ctrlDown = false;
  private comboUsed = false;
  private lastTapUpAt = 0;
  private holdTimer: ReturnType<typeof setTimeout> | null = null;

  constructor(cb: RightCtrlCallbacks, opts?: RightCtrlOptions) {
    this.cb = cb;
    this.holdMs = opts?.holdMs ?? 260;
    this.doubleTapMs = opts?.doubleTapMs ?? 350;
    this.hotkeyCode = opts?.hotkeyCode ?? 'ControlRight';
  }

  private clearHoldTimer(): void {
    if (this.holdTimer !== null) {
      clearTimeout(this.holdTimer);
      this.holdTimer = null;
    }
  }

  /** Sync external stop (e.g., Mic button click, Esc, Enter, engine stop). */
  resetToIdle(): void {
    this.clearHoldTimer();
    this.mode = 'idle';
    this.ctrlDown = false;
    this.comboUsed = false;
  }

  /** Sync external manual toggle ON (e.g., clicking Mic button). */
  setHandsFree(): void {
    this.clearHoldTimer();
    this.mode = 'hands-free';
  }

  onKeyDown(code: string, repeat: boolean, nowMs: number = Date.now()): void {
    if (code !== this.hotkeyCode) {
      // Another key pressed while hotkey is held -> treat as shortcut combo, never dictation
      if (this.ctrlDown) {
        this.comboUsed = true;
        this.clearHoldTimer();
        if (this.mode === 'ptt') {
          this.mode = 'idle';
          this.cb.onStop();
        }
      }
      return;
    }
    if (repeat) return;

    this.ctrlDown = true;
    this.comboUsed = false;

    // If currently in hands-free mode, a single Right Ctrl press stops dictation
    if (this.mode === 'hands-free') {
      this.mode = 'idle';
      this.lastTapUpAt = 0;
      this.cb.onStop();
      return;
    }

    // Check for second tap of a double-tap sequence
    if (this.lastTapUpAt > 0 && nowMs - this.lastTapUpAt <= this.doubleTapMs) {
      this.lastTapUpAt = 0;
      this.clearHoldTimer();
      this.mode = 'hands-free';
      this.cb.onStart('hands-free');
      return;
    }

    // Otherwise arm hold timer for Push-to-Talk
    this.clearHoldTimer();
    this.holdTimer = setTimeout(() => {
      this.holdTimer = null;
      if (this.ctrlDown && !this.comboUsed && this.mode === 'idle') {
        this.lastTapUpAt = 0;
        this.mode = 'ptt';
        this.cb.onStart('ptt');
      }
    }, this.holdMs);
  }

  onKeyUp(code: string, nowMs: number = Date.now()): void {
    if (code !== this.hotkeyCode) return;
    const wasDown = this.ctrlDown;
    const usedCombo = this.comboUsed;
    this.ctrlDown = false;
    this.comboUsed = false;
    this.clearHoldTimer();

    if (!wasDown) return;

    if (this.mode === 'ptt') {
      this.mode = 'idle';
      this.cb.onStop();
      return;
    }

    if (this.mode === 'idle' && !usedCombo) {
      // First clean tap completed; arm double-tap window
      this.lastTapUpAt = nowMs;
    }
  }

  onBlur(): void {
    const wasPtt = this.mode === 'ptt';
    this.clearHoldTimer();
    this.ctrlDown = false;
    this.comboUsed = false;
    if (wasPtt) {
      this.mode = 'idle';
      this.cb.onStop();
    }
  }

  destroy(): void {
    this.clearHoldTimer();
  }
}
