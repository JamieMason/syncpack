import type { APIRoute } from 'astro';
import { paths } from '../paths.ts';
import { site as project, requireSite } from '../site.ts';

/** Let a browser search these docs from its address bar. */
export const GET: APIRoute = ({ site }) => {
  const toUrl = (path: string) => new URL(path, requireSite(site)).href;
  return new Response(
    `<?xml version="1.0" encoding="UTF-8"?>
<OpenSearchDescription xmlns="http://a9.com/-/spec/opensearch/1.1/">
  <ShortName>${project.name}</ShortName>
  <Description>Search the ${project.name} documentation</Description>
  <InputEncoding>UTF-8</InputEncoding>
  <Image width="96" height="96" type="image/png">${toUrl('/favicon-96.png')}</Image>
  <Url type="text/html" template="${toUrl(paths.search)}?q={searchTerms}"/>
  <Url type="application/opensearchdescription+xml" rel="self" template="${toUrl(paths.openSearch)}"/>
</OpenSearchDescription>
`,
    { headers: { 'Content-Type': 'application/opensearchdescription+xml' } },
  );
};
