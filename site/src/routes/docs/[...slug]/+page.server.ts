import { error } from '@sveltejs/kit';
import docsPagesRaw from '#lib/generated/docs-pages.json';
import { docsMeta, type DocPage } from '#lib/data.ts';
import type { EntryGenerator, PageServerLoad } from './$types';

const docsPages = docsPagesRaw as Record<string, DocPage>;

export const entries: EntryGenerator = () => {
	return docsMeta.pages.filter((p) => p.slug.length > 0).map((p) => ({ slug: p.slug }));
};

export const load: PageServerLoad = ({ params }) => {
	const slug = params.slug.replace(/^\/+|\/+$/g, '');
	const doc = docsPages[slug];
	if (!doc) {
		error(404, `Documentation page "${slug}" not found`);
	}
	return { doc };
};
