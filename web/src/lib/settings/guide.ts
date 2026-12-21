import { providerNames, type AiProviderName } from '../ai/ai';
import { m } from '../paraglide/messages';
import type { Connection } from './services';

const dashboards: Record<Exclude<AiProviderName, 'ollama'>, string> = {
  openai: 'platform.openai.com',
  google: 'aistudio.google.com',
  anthropic: 'console.anthropic.com',
  xai: 'console.x.ai',
  moonshot: 'platform.moonshot.ai'
};

export function guideName(service: string) {
  const providers: Record<string, string> = providerNames;
  return service === 'oidc' ? m.settings_connection_oidc() : providers[service];
}

export function publicAddress(publicUrl: string | null | undefined, fallback = '') {
  return (publicUrl || fallback).replace(/\/+$/, '');
}

export function oidcCallback(address: string) {
  return address + '/api/auth/oidc/callback';
}

export function steps(service: string, address: string): { text: string; code?: string }[] {
  const restart = { text: m.guide_check() };
  if (service === 'oidc')
    return [
      { text: m.guide_oidc_create() },
      { text: m.guide_oidc_redirect(), code: oidcCallback(address) },
      { text: m.guide_oidc_copy() },
      restart
    ];
  if (service === 'ollama')
    return [
      { text: m.guide_ollama_start(), code: 'ollama pull llama3.1' },
      { text: m.guide_ollama_url() },
      restart,
      { text: m.guide_ollama_enable() }
    ];
  const sites: Record<string, string> = dashboards;
  return [
    { text: m.guide_key_create(), code: sites[service] },
    { text: m.guide_key_set() },
    restart,
    { text: m.guide_key_enable() }
  ];
}

// Match the meaning by suffix. Only the server supplies the variable names and their order.
function example(name: string, address: string) {
  if (name.endsWith('_PUBLIC_URL')) return address;
  if (name.endsWith('__ISSUER_URL')) return 'https://auth.example.org/application/o/melodico/';
  if (name.endsWith('__URL')) return 'http://192.168.1.50:11434';
  if (name.endsWith('__CLIENT_ID')) return m.guide_client_id();
  if (name.endsWith('__CLIENT_SECRET')) return m.guide_client_secret();
  if (name.endsWith('__TOKEN')) return m.guide_proxy_token();
  if (name.endsWith('__USERNAME')) return m.guide_proxy_user();
  if (name.endsWith('__PASSWORD')) return m.guide_proxy_password();
  return m.guide_api_key();
}

export function environment(connection: Connection, address: string) {
  const line = (name: string) => name + '=' + example(name, address);
  const lines = ['# ' + guideName(connection.name), ...connection.variables.map(line)];
  if (connection.optional_variables?.length) {
    lines.push('# ' + m.connection_optional_variables());
    for (const name of connection.optional_variables) lines.push('# ' + line(name));
  }
  return lines.join('\n');
}

export function checks(connection: Connection, publicUrl?: string | null) {
  const configured = connection.state !== 'not_configured';
  const rows = connection.variables.map((name) => {
    const present = name.endsWith('_PUBLIC_URL') ? !!publicUrl : configured;
    const secret = /SECRET|KEY|TOKEN|PASSWORD/.test(name);
    return {
      name,
      ok: present,
      status: !present ? m.guide_missing() : secret ? m.guide_hidden() : m.guide_set()
    };
  });
  if (configured) {
    const ok = connection.state === 'ok';
    rows.push({ name: m.guide_connection(), ok, status: ok ? m.guide_works() : m.guide_failed() });
  }
  return rows;
}
