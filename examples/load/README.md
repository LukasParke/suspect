# Load-testing example

A complete Petstore load-testing setup demonstrating phased open-loop arrivals,
weighted scenarios, workflow prerequisites (`before` / `dependsOn`), CSV data
feeding, think time, named environments, and SLO `ensure` gates. Full reference:
[docs/guide/load-testing.md](../../docs/guide/load-testing.md).

| File | Purpose |
|---|---|
| [`petstore.openapi.yaml`](petstore.openapi.yaml) | OpenAPI 3.1 Petstore contract |
| [`flows.arazzo.yaml`](flows.arazzo.yaml) | Three Arazzo workflows (`sign-in`, `browse`, `create-and-cleanup`) runnable under both `suspect test run` and `suspect test load` |
| [`pets.csv`](pets.csv) | Sequential CSV data rows bound to the `petName` input in the `writer` scenario |
| [`petstore.load.yaml`](petstore.load.yaml) | Six-phase load profile (`warmup`, `ramp`, `sustain`, `pause`, `spike`, `soak`), a 5-second `smoke` environment, and `ensure` thresholds/conditions |

## Running from the repository root

1. Start the mock gateway as the local target:

   ```console
   $ suspect traffic gateway examples/load/petstore.openapi.yaml -p 8080 --mode mock &
   ```

2. Inspect the resolved schedule without sending traffic:

   ```console
   $ suspect test load examples/load/petstore.load.yaml --dry-run
   ```

3. Run the 5-second `smoke` environment:

   ```console
   $ suspect test load examples/load/petstore.load.yaml -e smoke
   ```

4. Run the full six-phase profile and emit JSON + JUnit reports:

   ```console
   $ suspect test load examples/load/petstore.load.yaml \
       --report-file out/load-report.json \
       --junit out/load.xml
   ```

5. Or run the same `flows.arazzo.yaml` directly without a profile:

   ```console
   $ suspect test load examples/load/flows.arazzo.yaml \
       --workflow browse --rate 20 --duration 10s --base-url http://127.0.0.1:8080
   ```
