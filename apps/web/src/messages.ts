const messages = {
  en: {
    title: 'Core connection',
    checking: 'Checking', online: 'Online', offline: 'Offline',
    checkingDescription: 'Checking the selected Core health endpoint.',
    onlineDescription: 'The Xanode Core is responding.',
    offlineDescription: 'Check the Core address and retry the connection.',
    endpoint: 'Endpoint', version: 'Core version', refresh: 'Refresh status',
  },
  es: {
    title: 'Conexión al Core',
    checking: 'Comprobando', online: 'Conectado', offline: 'Desconectado',
    checkingDescription: 'Comprobando el estado del Core seleccionado.',
    onlineDescription: 'El Core de Xanode responde.',
    offlineDescription: 'Comprueba la dirección del Core y vuelve a conectar.',
    endpoint: 'Endpoint', version: 'Versión del Core', refresh: 'Actualizar estado',
  },
} as const;

export const locale = navigator.language.toLowerCase().startsWith('es') ? 'es' : 'en';
export const copy = messages[locale];
