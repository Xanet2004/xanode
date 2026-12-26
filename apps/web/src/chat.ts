export const localServer = 'http://127.0.0.1:3210';
export function serverOrigin(value: string): string {
  const url = new URL(value.trim());
  if (url.username || url.password || url.search || url.hash || url.pathname !== '/' ||
      (url.protocol !== 'https:' && !(url.protocol === 'http:' && ['localhost', '127.0.0.1', '[::1]'].includes(url.hostname)))) {
    throw new Error('Use an HTTPS server origin or local loopback HTTP.');
  }
  return url.origin;
}
export interface ServerConnection { origin: string; token: string; workspace?: string }
export interface Workspace { id:string; kind:string; title:string; archived:boolean; icon?:string; color?:string }
const local: ServerConnection = { origin: localServer, token: '' };

export interface Conversation { id: string; title: string; profile_id: string; created_at: number }
export interface TokenUsage { prompt_tokens?: number | null; output_tokens?: number | null; reasoning_tokens?: number | null; response_tokens?: number | null; effective_context_tokens?: number | null; effective_output_tokens?: number | null; reserved_image_tokens?: number | null; completion_reason?: string | null }
export interface Attachment { id: string; mime: string; width: number; height: number; bytes: number; filename?: string }
export interface Message { id: string; sequence: number; role: string; text: string; status: string; turn_id: string | null; error?: string | null; usage?: TokenUsage; attachments?: Attachment[]; inference_profile_id?: string }
export interface Model { id: string; label: string; model: string; kind: string; capabilities: { available: boolean; context_tokens: number; max_output_tokens?: number | null; streaming: boolean | null; tools: boolean | null; vision: boolean | null; reasoning_options?: (boolean|string)[] }; error: string | null }
export interface Activity { id: number; kind: string; status: string; reference?: string; created_at: number }
export interface ToolRequest { id: string; name: string; arguments: unknown; digest: string; nonce: string; status: string; expires_at: number }
export interface Turn { id: string; conversation_id: string; user_message_id: string; assistant_message_id: string; profile_id: string; status: string; text: string; error: string | null; phase?: string; usage?: TokenUsage; inference_profile_id?: string; activities?: Activity[]; reasoning?: string }
export function usageLabel(usage?: TokenUsage): string {
  return ([['Context limit',usage?.effective_context_tokens],['Output limit',usage?.effective_output_tokens],['Image reserve',usage?.reserved_image_tokens],['Prompt', usage?.prompt_tokens], ['Output total', usage?.output_tokens], ['Reasoning', usage?.reasoning_tokens], ['Response', usage?.response_tokens],['Completion',usage?.completion_reason]] as const).filter(([, count]) => count != null).map(([label, count]) => `${label}: ${count}`).join(' · ');
}
export interface Page { messages: Message[]; next_before: number | null }
export interface NewTurn { client_message_id: string; profile_id: string; text: string; retry_of?: string; attachment_ids?: string[] }

export async function api<T>(path: string, method = 'GET', body?: unknown, signal?: AbortSignal, connection = local): Promise<T> {
  const headers = new Headers();
  if (body !== undefined) headers.set('Content-Type', 'application/json');
  if (connection.token) headers.set('Authorization', `Bearer ${connection.token}`);
  if (connection.workspace) headers.set('X-Xanode-Workspace', connection.workspace);
  const response = await fetch(connection.origin + '/v1' + path, {
    method, signal: signal ?? AbortSignal.timeout(12000), credentials: 'omit', redirect: 'error', cache: 'no-store',
    headers, ...(body === undefined ? {} : { body: JSON.stringify(body) }),
  });
  if (!response.ok) {
    const error = await response.json().catch(() => null) as { message?: unknown } | null;
    throw new Error(typeof error?.message === 'string' ? error.message : 'The Core request failed.');
  }
  if (response.status === 204) return undefined as T;
  return response.json() as Promise<T>;
}

export function turnStream(id: string, connection = local) {
  return scopedStream(`/turns/${encodeURIComponent(id)}/stream`, connection);
}

export function scopedStream(path: string, connection: ServerConnection) {
  const controller = new AbortController();
  const listeners = new Map<string, (event: MessageEvent<string>) => void>();
  const stream = {
    addEventListener(name: string, listener: (event: MessageEvent<string>) => void) { listeners.set(name, listener); },
    onerror: () => {},
    close() { controller.abort(); },
  };
  async function connect() {
    for (let attempt = 0; !controller.signal.aborted; attempt++) {
      try {
        const headers = new Headers({ Accept: 'text/event-stream' });
        if (connection.token) headers.set('Authorization', `Bearer ${connection.token}`);
        if (connection.workspace) headers.set('X-Xanode-Workspace', connection.workspace);
        const response = await fetch(`${connection.origin}/v1${path}`, { headers, signal: controller.signal, credentials: 'omit', redirect: 'error', cache: 'no-store' });
        if (response.status === 401 || response.status === 403 || response.status === 404) { stream.onerror(); return; }
        if (!response.ok || !response.body) throw new Error('Stream unavailable');
        const reader = response.body.pipeThrough(new TextDecoderStream()).getReader();
        let buffer = '';
        try {
          while (!controller.signal.aborted) {
            const result = await reader.read();
            if (result.done) break;
            buffer += result.value;
            let end: number;
            while ((end = buffer.indexOf('\n\n')) >= 0) {
              const frame = buffer.slice(0, end); buffer = buffer.slice(end + 2);
              const name = frame.split('\n').find(line => line.startsWith('event:'))?.slice(6).trim();
              const data = frame.split('\n').find(line => line.startsWith('data:'))?.slice(5).trimStart();
              if (name && data !== undefined) listeners.get(name)?.(new MessageEvent(name, { data }));
            }
            if (buffer.length > 2_000_000) throw new Error('Invalid stream');
          }
        } finally { await reader.cancel().catch(() => undefined); reader.releaseLock(); }
      } catch { if (controller.signal.aborted) return; }
      if (attempt >= 5) { stream.onerror(); return; }
      await new Promise(resolve => setTimeout(resolve, Math.min(5000, 500 * 2 ** attempt)));
    }
  }
  queueMicrotask(() => void connect());
  return stream;
}

const errors: Record<string, string> = {
  worker_unavailable: 'The configured inference worker is unavailable.',
  provider_offline: 'The local model provider is offline.',
  provider_timeout: 'The local provider timed out.',
  model_unavailable: 'The configured model is not available locally.',
  vision_unavailable: 'This model cannot process images. Select a vision-capable model or configure a local vision delegate.',
  invalid_image: 'The image could not be decoded or prepared.',
  unsupported_file: 'The attachment is not a supported UTF-8 text or image file.',
  attachment_context_limit: 'The attached text does not fit the configured context. Remove the attachment, select a smaller file or increase the context.',
  context_limit: 'The context limit was exceeded. Select a larger context or shorten the message.',
  invalid_profile: 'The model profile is invalid or missing credentials.',
  invalid_provider_response: 'The model provider returned an invalid response.',
  empty_provider_response: 'The provider completed without visible answer text.',
  output_token_limit: 'The model reached its output token limit, including reasoning. Increase the output limit or adjust reasoning.',
  provider_disconnected: 'The provider disconnected before completing the response.',
  unsupported_reasoning: 'The selected model does not support this reasoning setting.',
  provider_error: 'The model provider rejected the request.',
  interrupted: 'The Core restarted before the response completed.',
  response_limit: 'The response exceeded the configured safety limit.',
  storage_error: 'Local storage could not save the response.',
};
export const errorText = (code: string | null) => errors[code ?? ''] ?? 'The turn did not complete.';
const generationLabels:Record<string,string> = {waiting_provider:'Waiting for provider',processing:'Processing request',awaiting_permission:'Waiting for owner permission',reasoning:'Reasoning',streaming:'Streaming response',committed:'Completed',cancelled:'Cancelled',failed:'Failed'};
export const generationLabel = (phase?: string) => generationLabels[phase ?? ''] ?? 'Waiting for response';
