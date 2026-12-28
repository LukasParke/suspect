"""json_rows reads the same values as json, and parses only what is asked for."""
import json
import tempfile
from pathlib import Path

from python import json_rows as rows

TEXT = r'''{
"format":"x",
"limits":{"depth":512},
"named":{
"a \"quoted\" name":{"n":1},
"é":[2],
"line\nbreak":"]"
},
"none":[
],
"rows":[
{"text":"a\nb"},
[],
"}",
7
]
}
'''
whole = json.loads(TEXT)
for newline in ('\n', '\r\n'):
    with tempfile.TemporaryDirectory() as folder:
        file = Path(folder, 'plan.json')
        file.write_bytes(TEXT.replace('\n', newline).encode())
        parsed = []

        def parse(text):
            parsed.append(text)
            return json.loads(text)

        document = rows.read(file, parse)
        assert (document['format'], document['limits']) == ('x', {'depth': 512})
        assert {name: len(document[name]) for name in ('named', 'none', 'rows')} == {'named': 3, 'none': 0, 'rows': 4}
        parsed.clear()
        assert document['rows'][2] == '}' and document['rows'][2] == '}'
        assert parsed == ['"}"'], parsed
        assert [document['rows'][index] for index in range(4)] == whole['rows'] == document['rows'].every()
        assert {name: document['named'][name] for name in whole['named']} == whole['named']
        assert document['none'].every() == []
        for member, missing in (('named', 'b'), ('rows', 4), ('rows', -5)):
            try:
                document[member][missing]
            except (KeyError, IndexError):
                pass
            else:
                raise AssertionError((member, missing))
print('json-rows-ok')
