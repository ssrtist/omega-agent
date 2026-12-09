export interface StatusAttentionCounts {
  running: number;
  questions: number;
  permissions: number;
  failed: number;
  stalled: number;
  finished: number;
  maxConcurrent: number;
}

export interface AttentionSegment {
  text: string;
  bold?: boolean;
}

/**
 * SB-01 / SB-03: Zero counts never show. Questions and permissions render bold.
 */
export function buildAttentionSummary(counts: StatusAttentionCounts): {
  showRunningDot: boolean;
  segments: AttentionSegment[];
  tooltip: string;
} {
  const segments: AttentionSegment[] = [];
  if (counts.running > 0) {
    segments.push({ text: `${counts.running} running` });
  }
  if (counts.questions > 0) {
    segments.push({
      text: `${counts.questions} ${counts.questions === 1 ? 'question' : 'questions'}`,
      bold: true,
    });
  }
  if (counts.permissions > 0) {
    segments.push({
      text: `${counts.permissions} ${counts.permissions === 1 ? 'permission' : 'permissions'}`,
      bold: true,
    });
  }
  if (counts.failed > 0) {
    segments.push({ text: `${counts.failed} failed` });
  }
  if (counts.stalled > 0) {
    segments.push({ text: `${counts.stalled} stalled` });
  }
  if (segments.length === 0 && counts.finished > 0) {
    segments.push({ text: `${counts.finished} ${counts.finished === 1 ? 'item' : 'items'}` });
  }
  if (segments.length === 0) {
    segments.push({ text: 'Nothing running' });
  }

  const tooltip = `Turns running: ${counts.running} of at most ${counts.maxConcurrent} at once`;
  return {
    showRunningDot: counts.running > 0,
    segments,
    tooltip,
  };
}
