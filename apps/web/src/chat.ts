const base = 'http://127.0.0.1:3210/v1';

export interface Conversation { id: string; title: string; profile_id: string; created_at: number }
export interface Message { id: string; sequence: number; role: string; text: string; status: string; turn_id: string | null }
export interface Model { id: string; label: string; model: string; kind: string; capabilities: { available: boolean; context_tokens: number; streaming: boolean | null; tools: boolean | null; vision: boolean | null }; error: string | null }
export interface Turn { id: string; conversation_id: string; user_message_id: string; assistant_message_id: string; profile_id: string; status: string; text: string; error: string | null }
export interface Page { messages: Message[]; next_before: number | null }
export interface NewTurn { client_message_id: string; profile_id: string; text: string; retry_of?: string }

export async function api<T>(path: string, method = 'GET', body?: unknown, signal?: AbortSignal): Promise<T> {
  const response = await fetch(base + path, {
    method, signal: signal ?? AbortSignal.timeout(12000), credentials: 'omit', redirect: 'error', cache: 'no-store',
    ...(body === undefined ? {} : { headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) }),
  });
  if (!response.ok) {
    const error = await response.json().catch(() => null) as { message?: unknown } | null;
    throw new Error(typeof error?.message === 'string' ? error.message : 'The Core request failed.');
  }
  if (response.status === 204) return undefined as T;
  return response.json() as Promise<T>;
}

export function turnStream(id: string): EventSource {
  return new EventSource(base + '/turns/' + encodeURIComponent(id) + '/stream');
}

const errors: Record<string, string> = {
  provider_offline: 'The local model provider is offline.',
  provider_timeout: 'The local provider timed out.',
  model_unavailable: 'The configured model is not available locally.',
  context_limit: 'The context limit was exceeded. Select a larger context or shorten the message.',
  invalid_profile: 'The model profile is invalid or missing credentials.',
  invalid_provider_response: 'The model provider returned an invalid response.',
  provider_error: 'The model provider rejected the request.',
  interrupted: 'The Core restarted before the response completed.',
  response_limit: 'The response exceeded the configured safety limit.',
  storage_error: 'Local storage could not save the response.',
};
export const errorText = (code: string | null) => errors[code ?? ''] ?? 'The turn did not complete.';
