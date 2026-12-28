import benchmarksRaw from '#lib/generated/benchmarks.json';
import type { BenchmarkSuite } from '#lib/data.ts';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = () => {
	return {
		benchmarks: benchmarksRaw as { suites: BenchmarkSuite[]; html: string }
	};
};
