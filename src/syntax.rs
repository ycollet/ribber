use boa_ast::{StatementListItem, expression::Expression, scope::Scope, statement::Statement};
use boa_interner::Interner;
use boa_parser::{Parser, Source};

pub fn function(source: &str, interner: &mut Interner) -> Result<Expression, String> {
    let script = Parser::new(Source::from_bytes(&format!("({source});")))
        .parse_script(&Scope::new_global(), interner)
        .map_err(|error| format!("Unsupported constructor or callback: {error}"))?;
    let [StatementListItem::Statement(statement)] = script.statements().statements() else {
        return Err("Expected one function".into());
    };
    let Statement::Expression(expression) = statement.as_ref() else {
        return Err("Expected a function expression".into());
    };
    Ok(if let Expression::Parenthesized(value) = expression {
        value.expression().clone()
    } else {
        expression.clone()
    })
}
