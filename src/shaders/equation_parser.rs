use evalexpr::*;

use crate::shaders::milkdrop_rewriter::rewrite_buffer_expressions;

#[derive(Debug, Clone)]
pub enum ExprElement {
    Text(String),
    Group(Vec<ExprElement>),
}

pub fn parse_to_elements(s: &str) -> Vec<ExprElement> {
    let mut result = Vec::new();
    let mut current_text = String::new();
    let mut stack: Vec<Vec<ExprElement>> = Vec::new();

    for c in s.chars() {
        if c == '(' {
            if !current_text.is_empty() {
                result.push(ExprElement::Text(current_text.clone()));
                current_text.clear();
            }
            stack.push(result);
            result = Vec::new();
        } else if c == ')' {
            if !current_text.is_empty() {
                result.push(ExprElement::Text(current_text.clone()));
                current_text.clear();
            }
            if let Some(mut parent) = stack.pop() {
                parent.push(ExprElement::Group(result));
                result = parent;
            }
        } else {
            current_text.push(c);
        }
    }
    if !current_text.is_empty() {
        result.push(ExprElement::Text(current_text));
    }
    while let Some(mut parent) = stack.pop() {
        parent.push(ExprElement::Group(result));
        result = parent;
    }
    result
}

pub fn split_by_char(elements: &[ExprElement], separator: char) -> Vec<Vec<ExprElement>> {
    let mut parts = Vec::new();
    let mut current_part = Vec::new();

    for el in elements {
        match el {
            ExprElement::Text(s) => {
                let mut last_idx = 0;
                for (idx, c) in s.char_indices() {
                    if c == separator {
                        let before = &s[last_idx..idx];
                        current_part.push(ExprElement::Text(before.to_string()));
                        parts.push(current_part);
                        current_part = Vec::new();
                        last_idx = idx + 1;
                    }
                }
                let remaining = &s[last_idx..];
                current_part.push(ExprElement::Text(remaining.to_string()));
            }
            ExprElement::Group(_) => {
                current_part.push(el.clone());
            }
        }
    }
    parts.push(current_part);
    parts
}

pub fn contains_char(elements: &[ExprElement], target: char) -> bool {
    for el in elements {
        if let ExprElement::Text(s) = el {
            if s.contains(target) {
                return true;
            }
        }
    }
    false
}

pub fn preprocess_elements(elements: &[ExprElement]) -> String {
    let args = split_by_char(elements, ',');
    let mut preprocessed_args = Vec::new();

    for arg in args {
        if contains_char(&arg, ';') {
            let prep = preprocess_elements_raw(&arg);
            let trimmed = prep.trim();
            if !trimmed.is_empty() {
                preprocessed_args.push(format!("({})", trimmed));
            }
        } else {
            let prep = preprocess_elements_raw(&arg);
            preprocessed_args.push(prep);
        }
    }
    preprocessed_args.join(", ")
}

pub fn preprocess_elements_raw(elements: &[ExprElement]) -> String {
    let mut result = String::new();
    for el in elements {
        match el {
            ExprElement::Text(s) => {
                result.push_str(s);
            }
            ExprElement::Group(inner) => {
                result.push('(');
                result.push_str(&preprocess_elements(inner));
                result.push(')');
            }
        }
    }
    result
}

pub fn parse_equations(eqs: &[String]) -> Vec<Node> {
    let mut nodes = Vec::new();
    for eq in eqs {
        let clean_eq = if let Some(comment_pos) = eq.find("//") {
            &eq[..comment_pos]
        } else {
            eq
        };
        let eq_rewritten = rewrite_buffer_expressions(clean_eq);
        let elements = parse_to_elements(&eq_rewritten);
        let statements = split_by_char(&elements, ';');
        for stmt in statements {
            let prep = preprocess_elements_raw(&stmt);
            let trimmed = prep.trim();
            if trimmed.is_empty() {
                continue;
            }
            let trimmed_lower = trimmed.to_lowercase();
            match build_operator_tree(&trimmed_lower) {
                Ok(node) => nodes.push(node),
                Err(e) => {
                    tracing::warn!("Failed to parse equation '{}': {}", trimmed_lower, e);
                }
            }
        }
    }
    nodes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_unmatched_parentheses() {
        let input = "n+=1)";
        let rewritten = crate::shaders::milkdrop_rewriter::rewrite_buffer_expressions(input);
        let elements = parse_to_elements(&rewritten);
        let prep = preprocess_elements_raw(&elements);
        assert_eq!(prep, "n+=1");

        let input_nested = "loop(bd_oct, bd_slot += 1););";
        let rewritten_nested =
            crate::shaders::milkdrop_rewriter::rewrite_buffer_expressions(input_nested);
        let elements_nested = parse_to_elements(&rewritten_nested);
        let statements = split_by_char(&elements_nested, ';');
        assert_eq!(statements.len(), 3); // "loop(bd_oct, bd_slot += 1)" and two empty statements

        let prep_stmt0 = preprocess_elements_raw(&statements[0]);
        assert_eq!(prep_stmt0, "loop(bd_oct,  bd_slot += 1)");

        let prep_stmt1 = preprocess_elements_raw(&statements[1]);
        assert_eq!(prep_stmt1.trim(), "");
    }

    #[test]
    fn test_modulo_rewrite() {
        let input = "stickybit = time%2;";
        let rewritten = crate::shaders::milkdrop_rewriter::rewrite_buffer_expressions(input);
        assert_eq!(rewritten, "stickybit = mod(time, 2);");

        let input_nested = "prog = (prog+beat)%8;";
        let rewritten_nested =
            crate::shaders::milkdrop_rewriter::rewrite_buffer_expressions(input_nested);
        assert_eq!(rewritten_nested, "prog = mod((prog+beat), 8);");
    }
}
