export type UiMode = 'simple' | 'power';

/**
 * WIN-01 / 03 §2.4: features hidden in Simple layout unless currently in use.
 */
export const SIMPLE_HIDES = new Set([
  'ribbon.automate',
  'share.chain',
  'library.custom_agents',
  'composer.effort',
  'composer.context',
  'composer.engine',
  'session.cache_chip',
  'session.engine_tag',
  'session.context_pct',
  'session.engine_filter',
  'statusbar.waiting_agents',
  'statusbar.context_pct',
  'work.triage_chips',
  'work.noise_btn',
  'settings.context_table',
  'settings.engine_rule_text',
] as const);

export function isFeatureVisible(
  mode: UiMode,
  featureKey: string,
  inUse = false,
): boolean {
  if (mode === 'power') return true;
  if (inUse) return true;
  return !SIMPLE_HIDES.has(featureKey as never);
}

export function isWorkTypeVisibleInMode(
  mode: UiMode,
  wt: { id: string; visibleInSimple?: boolean; hasItems?: boolean; hasWatched?: boolean; kind?: string },
): boolean {
  if (mode === 'power') return true;
  if (wt.id === 'repos') return true;
  if (wt.id === 'other') return Boolean(wt.hasItems);
  if (wt.kind === 'messages' && !wt.hasWatched) return false;
  return Boolean(wt.visibleInSimple);
}
