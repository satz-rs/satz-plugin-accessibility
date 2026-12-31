//! Arena tree sink for html5ever, adapted from `satz-project`'s extractor.
//! Nodes live in one `Vec` with parent/child indices, so dropping a deep tree
//! is not recursive. Template contents are separate document nodes that are
//! never children, so walks from the document skip them. Parse errors are
//! ignored: they never become findings (BR2.6).
use html5ever::{
    Attribute, QualName, TokenizerResult,
    buffer_queue::BufferQueue,
    tendril::StrTendril,
    tokenizer::{TagKind, Token, TokenSink, TokenSinkResult, Tokenizer},
    tree_builder::{ElementFlags, NodeOrText, QuirksMode, TreeBuilder, TreeSink},
};
use std::{
    borrow::Cow,
    cell::{Cell, Ref, RefCell},
};

pub enum Data {
    Document,
    Element {
        name: QualName,
        attributes: Vec<Attribute>,
        template: Option<usize>,
        mathml_integration: bool,
    },
    Text(StrTendril),
    Other,
}

pub struct Node {
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub data: Data,
}

pub struct Parsed {
    pub nodes: Vec<Node>,
    pub authored_html_root: bool,
}

/// Parses once, retaining whether source tokens actually authored the HTML root.
/// Node 0 is the document; an implicitly synthesized root does not count.
pub fn parse(html: &str) -> Parsed {
    let tokenizer = Tokenizer::new(
        ObservedBuilder {
            inner: TreeBuilder::new(Sink::new(), Default::default()),
        },
        Default::default(),
    );
    let input = BufferQueue::default();
    input.push_back(html.into());
    // Match html5ever's driver: scripts suspend tokenization without executing.
    while let TokenizerResult::Script(_) = tokenizer.feed(&input) {}
    tokenizer.end();
    let sink = tokenizer.sink.inner.sink;
    Parsed {
        authored_html_root: sink.authored_html_root.get(),
        nodes: sink.nodes.into_inner(),
    }
}

struct ObservedBuilder {
    inner: TreeBuilder<usize, Sink>,
}

impl TokenSink for ObservedBuilder {
    type Handle = usize;

    fn process_token(&self, token: Token, line_number: u64) -> TokenSinkResult<usize> {
        let is_html_start = matches!(
            &token,
            Token::TagToken(tag) if tag.kind == TagKind::StartTag && tag.name.as_ref() == "html"
        );
        let previous = self.inner.sink.processing_html_start.replace(is_html_start);
        let result = self.inner.process_token(token, line_number);
        self.inner.sink.processing_html_start.set(previous);
        result
    }

    fn end(&self) {
        self.inner.end();
    }

    fn adjusted_current_node_present_but_not_in_html_namespace(&self) -> bool {
        self.inner
            .adjusted_current_node_present_but_not_in_html_namespace()
    }
}

struct Sink {
    nodes: RefCell<Vec<Node>>,
    processing_html_start: Cell<bool>,
    authored_html_root: Cell<bool>,
}

impl Sink {
    fn new() -> Self {
        Self {
            nodes: RefCell::new(vec![Node {
                parent: None,
                children: vec![],
                data: Data::Document,
            }]),
            processing_html_start: Cell::new(false),
            authored_html_root: Cell::new(false),
        }
    }
    fn node(&self, data: Data) -> usize {
        let mut nodes = self.nodes.borrow_mut();
        nodes.push(Node {
            parent: None,
            children: vec![],
            data,
        });
        nodes.len() - 1
    }
    fn detach(nodes: &mut [Node], id: usize) {
        if let Some(parent) = nodes[id].parent.take() {
            nodes[parent].children.retain(|child| *child != id);
        }
    }
    fn insert(&self, parent: usize, index: usize, child: NodeOrText<usize>) {
        let mut nodes = self.nodes.borrow_mut();
        match child {
            NodeOrText::AppendNode(id) => {
                Self::detach(&mut nodes, id);
                let index = index.min(nodes[parent].children.len());
                nodes[parent].children.insert(index, id);
                nodes[id].parent = Some(parent);
            }
            NodeOrText::AppendText(text) => {
                let previous = index
                    .checked_sub(1)
                    .and_then(|index| nodes[parent].children.get(index).copied());
                if let Some(previous) = previous
                    && let Data::Text(existing) = &mut nodes[previous].data
                {
                    existing.push_tendril(&text);
                    return;
                }
                let id = nodes.len();
                nodes.push(Node {
                    parent: Some(parent),
                    children: vec![],
                    data: Data::Text(text),
                });
                let index = index.min(nodes[parent].children.len());
                nodes[parent].children.insert(index, id);
            }
        }
    }
}

// The `unreachable!`/`expect` calls below guard html5ever's TreeSink handle
// contract (it only asks element questions of element handles); input HTML
// cannot reach them.
impl TreeSink for Sink {
    type Handle = usize;
    type Output = Self;
    type ElemName<'a> = Ref<'a, QualName>;
    fn finish(self) -> Self {
        self
    }
    fn parse_error(&self, _: Cow<'static, str>) {}
    fn get_document(&self) -> usize {
        0
    }
    fn elem_name<'a>(&'a self, target: &'a usize) -> Ref<'a, QualName> {
        Ref::map(self.nodes.borrow(), |nodes| match &nodes[*target].data {
            Data::Element { name, .. } => name,
            _ => unreachable!("TreeSink element-handle contract"),
        })
    }
    fn create_element(
        &self,
        name: QualName,
        attributes: Vec<Attribute>,
        flags: ElementFlags,
    ) -> usize {
        // In document parsing, only the root can be created as an HTML html
        // element. Synthesized roots have no active source html token.
        if self.processing_html_start.get() && html_root_name(&name) {
            self.authored_html_root.set(true);
        }
        let template = flags.template.then(|| self.node(Data::Document));
        self.node(Data::Element {
            name,
            attributes,
            template,
            mathml_integration: flags.mathml_annotation_xml_integration_point,
        })
    }
    fn create_comment(&self, _: StrTendril) -> usize {
        self.node(Data::Other)
    }
    fn create_pi(&self, _: StrTendril, _: StrTendril) -> usize {
        self.node(Data::Other)
    }
    fn append(&self, parent: &usize, child: NodeOrText<usize>) {
        let index = self.nodes.borrow()[*parent].children.len();
        self.insert(*parent, index, child);
    }
    fn append_based_on_parent_node(
        &self,
        element: &usize,
        previous: &usize,
        child: NodeOrText<usize>,
    ) {
        if self.nodes.borrow()[*element].parent.is_some() {
            self.append_before_sibling(element, child);
        } else {
            self.append(previous, child);
        }
    }
    fn append_doctype_to_document(&self, _: StrTendril, _: StrTendril, _: StrTendril) {}
    fn get_template_contents(&self, target: &usize) -> usize {
        match self.nodes.borrow()[*target].data {
            Data::Element {
                template: Some(contents),
                ..
            } => contents,
            _ => unreachable!("TreeSink template-handle contract"),
        }
    }
    fn same_node(&self, left: &usize, right: &usize) -> bool {
        left == right
    }
    fn set_quirks_mode(&self, _: QuirksMode) {}
    fn append_before_sibling(&self, sibling: &usize, child: NodeOrText<usize>) {
        let (parent, index) = {
            let nodes = self.nodes.borrow();
            let parent = nodes[*sibling]
                .parent
                .expect("TreeSink sibling-parent contract");
            let index = nodes[parent]
                .children
                .iter()
                .position(|child| child == sibling)
                .expect("TreeSink sibling membership contract");
            (parent, index)
        };
        self.insert(parent, index, child);
    }
    fn add_attrs_if_missing(&self, target: &usize, attributes: Vec<Attribute>) {
        let mut nodes = self.nodes.borrow_mut();
        let node = &mut nodes[*target];
        if self.processing_html_start.get()
            && node.parent == Some(0)
            && matches!(&node.data, Data::Element { name, .. } if html_root_name(name))
        {
            self.authored_html_root.set(true);
        }
        if let Data::Element {
            attributes: existing,
            ..
        } = &mut node.data
        {
            for attribute in attributes {
                if !existing.iter().any(|old| old.name == attribute.name) {
                    existing.push(attribute);
                }
            }
        }
    }
    fn remove_from_parent(&self, target: &usize) {
        Self::detach(&mut self.nodes.borrow_mut(), *target);
    }
    fn reparent_children(&self, node: &usize, new_parent: &usize) {
        let children = std::mem::take(&mut self.nodes.borrow_mut()[*node].children);
        for child in children {
            self.append(new_parent, NodeOrText::AppendNode(child));
        }
    }
    fn is_mathml_annotation_xml_integration_point(&self, target: &usize) -> bool {
        matches!(
            self.nodes.borrow()[*target].data,
            Data::Element {
                mathml_integration: true,
                ..
            }
        )
    }
}

fn html_root_name(name: &QualName) -> bool {
    name.ns.as_ref() == "http://www.w3.org/1999/xhtml" && name.local.as_ref() == "html"
}
