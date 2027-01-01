import type { APIRoute } from 'astro';
import { type DocPage, getDocPages } from '../../docs.ts';
import { drawCard } from '../../social/card.ts';
import { getCardPath } from '../../social/card-size.ts';

export async function getStaticPaths() {
  return (await getDocPages()).map(page => ({
    params: { path: getCardPath(page.path).slice('/og/'.length, -'.png'.length) },
    props: { page },
  }));
}

export const GET: APIRoute<{ page: DocPage }> = ({ props }) => drawCard(props.page);
