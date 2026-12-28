//! The `ClientParameters` class: header parameters that a client sends itself.
use super::{Plan, emit::comment_inline};
use crate::http_protocol::{ClientParameterPlan, client_parameters};

const HTTP: &[(&str, &str)] = &[(
    "        /** How often a failed call is sent again when that is safe, 0 through 10; null keeps the SDK's default. See the guide. */\n        public ?int $maxRetries = null,\n",
    "        /** Sent with every operation that declares them. */\n        public ClientParameters $parameters = new ClientParameters(),\n",
)];
const PROTOCOL: &[(&str, &str)] = &[(
    "                default: throw new SdkError('protocol','unknown parameter location');\n            }\n            $call->check();\n        }\n",
    r#"        if(self::optional($operation,'client_parameters')!==null){foreach(self::list($operation,'client_parameters') as$used){
            $member=self::text($used,'member');$value=$options->parameters->value($member);
            if($value===null){if(self::flag($used,'required')){throw new SdkError('request_validation',$member.' is required: set it in ClientOptions::$parameters');}continue;}
            if(preg_match('/[\x00-\x08\x0a-\x1f\x7f]/',$value)!==0){throw new SdkError('request_validation','control character in the client parameter '.$member);}
            $headers[strtolower(self::text($used,'name'))]=$value;
        }}
"#,
)];

/// One of the static runtime files, with what it needs to send the parameters.
pub(super) fn runtime(plan: &Plan, name: &str, runtime: &str) -> String {
    let hooks = match name {
        "Http.php" => HTTP,
        "Protocol.php" => PROTOCOL,
        _ => &[],
    };
    client_parameters::hooked(&plan.surface.protocol, runtime, hooks)
}

pub(super) fn source(plan: &Plan) -> Option<String> {
    let parameters = plan.surface.protocol.client_parameters();
    if parameters.is_empty() {
        return None;
    }
    let mut code = format!(
        "<?php\ndeclare(strict_types=1);\n\nnamespace {};\n\n/** Values that belong to the client and not to one call. The client sends each one with every operation that declares it. */\nfinal readonly class ClientParameters\n{{\n    public function __construct(\n",
        plan.config().namespace
    );
    for parameter in parameters {
        code.push_str(&format!(
            "        /** {}{} */\n        public ?string ${} = null,\n",
            comment_inline(&parameter.summary()),
            if parameter.deprecated() {
                " @deprecated The API description says so."
            } else {
                ""
            },
            parameter.member()
        ));
    }
    code.push_str("    ) {\n    }\n\n    /** @internal */\n    public function value(string $member): ?string\n    {\n        return match ($member) {\n");
    for parameter in parameters {
        let member = parameter.member();
        code.push_str(&format!("            '{member}' => $this->{member},\n"));
    }
    code.push_str("            default => null,\n        };\n    }\n}\n");
    Some(code)
}

/// `new ClientParameters(clientIdentifier: "abc123")`
pub(super) fn literal(parameters: &[&ClientParameterPlan]) -> String {
    let arguments: Vec<_> = parameters
        .iter()
        .map(|parameter| {
            format!(
                "{}: {}",
                parameter.member(),
                super::emit::php(parameter.sample())
            )
        })
        .collect();
    format!("new ClientParameters({})", arguments.join(", "))
}
