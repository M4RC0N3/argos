// The words the rail says a session's state with: a word, never a colored badge.

import type { Activity } from './types';

export const ACTIVITY_LABEL: Record<Activity, string> = {
	starting: 'abrindo',
	working: 'trabalhando',
	waiting: 'esperando você',
	background: 'em segundo plano',
	idle: 'parada',
	// No Janus on this Mac: nothing says what the session does.
	unknown: 'sem estado'
};

export const CLOSED_LABEL = 'fechada';

/** Why a session waits for him, from the Janus record. */
export const REASON_LABEL: Record<string, string> = {
	question: 'pergunta',
	permission: 'permissão',
	failed: 'caiu'
};
