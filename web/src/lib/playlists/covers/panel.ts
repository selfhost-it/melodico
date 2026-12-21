import { ApiError } from '../../api/errors';
import { aiErrorMessage } from '../../ai/ai';
import { m } from '../../paraglide/messages';
import { coverWhen, type Panel, type CoverImage } from '../cover';

export type Kind = 'auto' | 'upload' | 'ai';
export type Selection = { src: Kind; sel?: number };
export type Availability = 'permission' | 'provider' | 'available';

export function availability(permitted: boolean, provider: boolean): Availability {
  return !permitted ? 'permission' : provider ? 'available' : 'provider';
}

export function select(src: Kind, images: CoverImage[], sel?: number | null): Selection {
  const image =
    images.find((i) => i.id === sel && i.source === src) ?? images.find((i) => i.source === src);
  return { src, sel: image?.id };
}

export function initial(panel: Panel): Selection {
  const kind = panel.cover_kind;
  return select(
    kind === 'collage' ? 'auto' : kind === 'upload' ? 'upload' : 'ai',
    panel.images,
    panel.cover_id
  );
}

export function preview(panel: Panel, selection: Selection, busy: boolean) {
  const { src, sel } = selection;
  const image = panel.images.find((i) => i.id === sel && i.source === src);
  const appliedHere =
    src === 'auto' ? panel.cover_kind === 'collage' : !!image && image.id === panel.cover_id;
  const canApply = !appliedHere && !busy && (src === 'auto' || !!image);
  const note = appliedHere ? m.cover_foot_current() : m.cover_foot_confirm();
  return { image, appliedHere, canApply, note };
}

export function caption(src: Kind, image: CoverImage | undefined, now: Date) {
  if (src === 'auto') return m.cover_caption_auto();
  if (!image) return src === 'upload' ? m.cover_caption_no_file() : m.cover_caption_empty();
  const when = coverWhen(new Date(image.created_at * 1000), now);
  return src === 'upload' ? m.cover_caption_uploaded({ when }) : m.cover_caption_created({ when });
}

export function imageLabel(image: CoverImage, when: string, active: boolean) {
  if (image.source === 'ai')
    return active ? m.cover_history_ai_in_use({ when }) : m.cover_history_ai({ when });
  return active ? m.cover_history_upload_in_use({ when }) : m.cover_history_upload({ when });
}

type Usage = Panel['usage'];
export function atLimit(usage: Usage) {
  return usage.used >= usage.limit;
}
export function genOff(text: string, busy: boolean, usage: Usage) {
  return !text.trim() || busy || atLimit(usage);
}
export function usageText(usage: Usage) {
  if (usage.limit === 0) return m.cover_usage_disabled();
  return atLimit(usage)
    ? m.cover_usage_full({ limit: usage.limit })
    : m.cover_usage({ used: usage.used, limit: usage.limit });
}

export type GenerationError = { title: string; text: string };

export function generationError(e: unknown): GenerationError {
  if (e instanceof ApiError) {
    if (e.code === 'ai_user_limit' || e.code === 'ai_server_limit') {
      return {
        title: m.cover_error_limit_title(),
        text: e.code === 'ai_server_limit' ? m.ai_server_limit() : m.cover_error_limit_text()
      };
    }
    if (
      e.code === 'provider_error' &&
      e.details &&
      typeof e.details === 'object' &&
      'reason' in e.details
    ) {
      switch (e.details.reason) {
        case 'invalid_key':
          return { title: m.cover_error_key_title(), text: m.cover_error_key_text() };
        case 'refused':
          return { title: m.cover_error_refused_title(), text: m.cover_error_refused_text() };
        case 'timeout':
          return { title: m.cover_error_timeout_title(), text: m.cover_error_timeout_text() };
      }
    }
  }
  return { title: m.cover_ai_failed(), text: aiErrorMessage(e) ?? m.ai_provider_error() };
}
