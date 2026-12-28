import changelogRaw from '#lib/generated/changelog.json';
import type { TocHeading } from '#lib/data.ts';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = () => {
	return {
		changelog: changelogRaw as { html: string; toc: TocHeading[] }
	};
};
