import { api, type Status } from './api';

export const session = $state<{ status: Status | null }>({ status: null });

export async function refresh(): Promise<Status> {
	session.status = await api<Status>('/status');
	return session.status;
}
