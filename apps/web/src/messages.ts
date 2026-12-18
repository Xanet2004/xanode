const messages = {
  en: {
    title: 'Core connection',
    checking: 'Checking', online: 'Online', offline: 'Offline',
    checkingDescription: 'Checking the local health endpoint.',
    onlineDescription: 'The local Xanode Core is responding.',
    offlineDescription: 'Start the local Core and retry the connection.',
    endpoint: 'Endpoint', version: 'Core version', refresh: 'Refresh status',
  },
  es: {
    title: 'Conexión al Core',
    checking: 'Comprobando', online: 'Conectado', offline: 'Desconectado',
    checkingDescription: 'Comprobando el endpoint de salud local.',
    onlineDescription: 'El Core local de Xanode responde.',
    offlineDescription: 'Inicia el Core local y vuelve a comprobar la conexión.',
    endpoint: 'Endpoint', version: 'Versión del Core', refresh: 'Actualizar estado',
  },
} as const;

export const locale = navigator.language.toLowerCase().startsWith('es') ? 'es' : 'en';
export const copy = messages[locale];
