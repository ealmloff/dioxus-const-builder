//! A const-view-builder prototype for the published `dioxus-core` API.
//!
//! This keeps the call-site shape used by this repo:
//!
//! ```rust
//! # use dioxus_const_builder::{html, prelude::*};
//! let vnode = html::main()
//!     .class("dashboard")
//!     .child(html::h1().child("Title"))
//!     .into_vnode();
//! ```
//!
//! It does not leak. Static template nodes, attributes, and paths are promoted
//! from associated constants backed by the repository's `const_vec::ConstVec`.

use core::marker::PhantomData;

use const_vec::ConstVec;
use dioxus_core::{
    Attribute, DynamicNode, Event, IntoAttributeValue, IntoDynNode, ListenerCallback, Template,
    TemplateAttribute, TemplateNode, VComponent, VNode,
};

/// Default const storage capacity for generated template data.
pub const DEFAULT_CAP: usize = 1024;

type NodeStorage<const CAP: usize = DEFAULT_CAP> = ConstVec<TemplateNode, CAP>;
type AttrStorage<const CAP: usize = DEFAULT_CAP> = ConstVec<TemplateAttribute, CAP>;
type PathStorage<const CAP: usize = DEFAULT_CAP> = ConstVec<u8, CAP>;
type PathListStorage<const CAP: usize = DEFAULT_CAP> = ConstVec<&'static [u8], CAP>;

/// Type-level natural number used for child path segments.
pub trait Nat {
    /// The numeric value.
    const USIZE: usize;
    /// The numeric value as a path byte.
    const U8: u8;
}

/// Zero.
pub enum Z {}

/// Successor.
pub struct S<N>(PhantomData<N>);

impl Nat for Z {
    const USIZE: usize = 0;
    const U8: u8 = 0;
}

impl<N: Nat> Nat for S<N> {
    const USIZE: usize = N::USIZE + 1;
    const U8: u8 = N::U8 + 1;
}

/// The local root path for a view before it is placed into its parent.
pub struct LocalRoot;

/// The absolute root path outside all local views.
pub struct AbsoluteRoot;

/// A template path with one appended segment.
pub struct PathSnoc<Path, Segment>(PhantomData<(Path, Segment)>);

type RootElementPath = PathSnoc<AbsoluteRoot, Z>;

/// A type-level template path.
pub trait Path {
    /// Path bytes in the same shape published `Template::new` expects.
    const BYTES: PathStorage;

    /// Path bytes as a promoted static slice.
    const SLICE: &'static [u8] = Self::BYTES.as_slice();
}

impl Path for LocalRoot {
    const BYTES: PathStorage = PathStorage::new_with_max_size();
}

impl Path for AbsoluteRoot {
    const BYTES: PathStorage = PathStorage::new_with_max_size();
}

impl<PathPrefix, Segment> Path for PathSnoc<PathPrefix, Segment>
where
    PathPrefix: Path,
    Segment: Nat,
{
    const BYTES: PathStorage = {
        let mut bytes = PathPrefix::BYTES;
        bytes.push(Segment::U8);
        bytes
    };
}

/// Append a child segment to a type-level path.
pub trait AppendPath<Segment: Nat> {
    /// The resulting path.
    type Output: Path;
}

impl<PathPrefix, Segment> AppendPath<Segment> for PathPrefix
where
    PathPrefix: Path,
    Segment: Nat,
{
    type Output = PathSnoc<PathPrefix, Segment>;
}

/// Rebase a local path under a concrete parent path.
pub trait RebasePath<Base: Path> {
    /// Rebasing result.
    type Output: Path;
}

impl<Base: Path> RebasePath<Base> for LocalRoot {
    type Output = Base;
}

impl<Base, Prefix, Segment> RebasePath<Base> for PathSnoc<Prefix, Segment>
where
    Base: Path,
    Prefix: RebasePath<Base>,
    Segment: Nat,
    <Prefix as RebasePath<Base>>::Output: AppendPath<Segment>,
{
    type Output = <<Prefix as RebasePath<Base>>::Output as AppendPath<Segment>>::Output;
}

/// Empty type-level list.
#[derive(Clone, Copy, Debug, Default)]
pub struct Nil;

/// Type-level append-list node.
#[derive(Clone, Copy, Debug)]
pub struct Snoc<List, Item> {
    list: List,
    item: Item,
}

/// Common list length.
pub trait TypeList {
    /// The number of items in the list.
    const LEN: usize;
}

impl TypeList for Nil {
    const LEN: usize = 0;
}

impl<List: TypeList, Item> TypeList for Snoc<List, Item> {
    const LEN: usize = List::LEN + 1;
}

/// A count type.
pub trait Count {
    /// The count.
    const LEN: usize;
}

impl<T: TypeList> Count for T {
    const LEN: usize = T::LEN;
}

/// Sum of two count types.
pub struct Sum<A, B>(PhantomData<(A, B)>);

impl<A: Count, B: Count> Count for Sum<A, B> {
    const LEN: usize = A::LEN + B::LEN;
}

/// A list of dynamic paths in dynamic-id order.
pub trait PathList: TypeList {
    /// Dynamic paths as const storage.
    const PATHS: PathListStorage;

    /// Dynamic paths as a promoted static slice.
    const SLICE: &'static [&'static [u8]] = Self::PATHS.as_slice();
}

impl PathList for Nil {
    const PATHS: PathListStorage = PathListStorage::new_with_max_size();
}

impl<List, Item> PathList for Snoc<List, Item>
where
    List: PathList,
    Item: Path,
{
    const PATHS: PathListStorage = {
        let mut paths = List::PATHS;
        paths.push(Item::SLICE);
        paths
    };
}

/// Rebase and append a source path list onto a target path list.
pub trait RebaseAppendPaths<Target: PathList, Base: Path>: PathList {
    /// The appended path list.
    type Output: PathList;
}

impl<Target, Base> RebaseAppendPaths<Target, Base> for Nil
where
    Target: PathList,
    Base: Path,
{
    type Output = Target;
}

impl<List, Item, Target, Base> RebaseAppendPaths<Target, Base> for Snoc<List, Item>
where
    List: RebaseAppendPaths<Target, Base>,
    Item: Path + RebasePath<Base>,
    Target: PathList,
    Base: Path,
{
    type Output =
        Snoc<<List as RebaseAppendPaths<Target, Base>>::Output, <Item as RebasePath<Base>>::Output>;
}

/// Static element tag metadata.
pub trait TagName {
    /// Element tag name.
    const NAME: &'static str;
    /// Element namespace.
    const NAMESPACE: Option<&'static str> = None;
}

/// Static attribute metadata.
pub trait AttributeDescriptor {
    /// Attribute name.
    const NAME: &'static str;
    /// Attribute namespace.
    const NAMESPACE: Option<&'static str> = None;
    /// Whether the renderer should always write the attribute.
    const VOLATILE: bool = false;
}

/// Static attribute value metadata.
pub trait StaticAttributeValue {
    /// Attribute value.
    const VALUE: &'static str;
}

/// Static text metadata.
pub trait StaticText {
    /// Text value.
    const TEXT: &'static str;
}

/// One static text node.
#[derive(Clone, Copy, Debug)]
pub struct Text<T>(PhantomData<T>);

/// Create a static text view.
pub const fn text<T: StaticText>() -> Text<T> {
    Text(PhantomData)
}

/// A static attribute assembled from a generated descriptor and value.
#[derive(Clone, Copy, Debug)]
pub struct StaticAttr<Descriptor, Value>(PhantomData<(Descriptor, Value)>);

/// A dynamic attribute slot.
#[derive(Clone, Debug)]
pub struct DynAttrs {
    attrs: Box<[Attribute]>,
}

/// Create a dynamic attribute slot with a single attribute.
pub fn attr_dyn<T>(
    name: &'static str,
    value: impl IntoAttributeValue<T>,
    namespace: Option<&'static str>,
    volatile: bool,
) -> DynAttrs {
    DynAttrs {
        attrs: Box::new([Attribute::new(name, value, namespace, volatile)]),
    }
}

/// A static attribute value wrapper for generated attribute builder methods.
#[derive(Clone, Copy, Debug)]
pub struct StaticValue<Value>(PhantomData<Value>);

/// Create a static value marker.
pub const fn static_value<Value: StaticAttributeValue>() -> StaticValue<Value> {
    StaticValue(PhantomData)
}

/// An attribute attached at a specific local dynamic-attribute offset.
#[derive(Clone, Debug)]
pub struct AttrAt<Attr, PriorAttrPaths> {
    attr: Attr,
    _marker: PhantomData<PriorAttrPaths>,
}

/// A view that can appear in an element attribute list.
pub trait AttrView {
    /// Updated local dynamic-attribute path list after appending this attribute.
    type UpdatedPaths<Paths: PathList, CurrentPath: Path>: PathList;
}

impl<Descriptor, Value> AttrView for StaticAttr<Descriptor, Value>
where
    Descriptor: AttributeDescriptor,
    Value: StaticAttributeValue,
{
    type UpdatedPaths<Paths: PathList, CurrentPath: Path> = Paths;
}

impl AttrView for DynAttrs {
    type UpdatedPaths<Paths: PathList, CurrentPath: Path> = Snoc<Paths, CurrentPath>;
}

/// Build a template attribute with an outer dynamic-attribute offset.
pub trait BuildAttr<AttrOffset: Count> {
    /// The template attribute.
    const ATTR: TemplateAttribute;
}

impl<Descriptor, Value, Prior, AttrOffset> BuildAttr<AttrOffset>
    for AttrAt<StaticAttr<Descriptor, Value>, Prior>
where
    Descriptor: AttributeDescriptor,
    Value: StaticAttributeValue,
    Prior: TypeList,
    AttrOffset: Count,
{
    const ATTR: TemplateAttribute = TemplateAttribute::Static {
        name: Descriptor::NAME,
        value: Value::VALUE,
        namespace: Descriptor::NAMESPACE,
    };
}

impl<Prior, AttrOffset> BuildAttr<AttrOffset> for AttrAt<DynAttrs, Prior>
where
    Prior: TypeList,
    AttrOffset: Count,
{
    const ATTR: TemplateAttribute = TemplateAttribute::Dynamic {
        id: AttrOffset::LEN + Prior::LEN,
    };
}

/// A list of template attributes.
pub trait AttrListBuild<AttrOffset: Count>: TypeList {
    /// The template attributes as const storage.
    const ATTRS: AttrStorage;

    /// The template attributes as a promoted static slice.
    const SLICE: &'static [TemplateAttribute] = Self::ATTRS.as_slice();
}

impl<AttrOffset: Count> AttrListBuild<AttrOffset> for Nil {
    const ATTRS: AttrStorage = AttrStorage::new_with_max_size();
}

impl<List, Item, AttrOffset> AttrListBuild<AttrOffset> for Snoc<List, Item>
where
    List: AttrListBuild<AttrOffset>,
    Item: BuildAttr<AttrOffset>,
    AttrOffset: Count,
{
    const ATTRS: AttrStorage = {
        let mut attrs = List::ATTRS;
        attrs.push(Item::ATTR);
        attrs
    };
}

fn set_slot<T>(slots: &mut Vec<Option<T>>, id: usize, value: T) {
    if slots.len() <= id {
        slots.resize_with(id + 1, || None);
    }
    assert!(slots[id].is_none(), "dynamic slot {id} was written twice");
    slots[id] = Some(value);
}

fn finish_slots<T>(slots: Vec<Option<T>>, expected: usize, label: &str) -> Box<[T]> {
    assert_eq!(slots.len(), expected, "{label} count mismatch");
    slots
        .into_iter()
        .enumerate()
        .map(|(id, value)| value.unwrap_or_else(|| panic!("{label} slot {id} was not written")))
        .collect()
}

trait CollectAttr<AttrOffset: Count> {
    fn collect_attr(self, attrs: &mut Vec<Option<Box<[Attribute]>>>);
}

impl<Descriptor, Value, Prior, AttrOffset> CollectAttr<AttrOffset>
    for AttrAt<StaticAttr<Descriptor, Value>, Prior>
where
    Descriptor: AttributeDescriptor,
    Value: StaticAttributeValue,
    Prior: TypeList,
    AttrOffset: Count,
{
    fn collect_attr(self, _attrs: &mut Vec<Option<Box<[Attribute]>>>) {}
}

impl<Prior, AttrOffset> CollectAttr<AttrOffset> for AttrAt<DynAttrs, Prior>
where
    Prior: TypeList,
    AttrOffset: Count,
{
    fn collect_attr(self, attrs: &mut Vec<Option<Box<[Attribute]>>>) {
        set_slot(attrs, AttrOffset::LEN + Prior::LEN, self.attr.attrs);
    }
}

trait CollectAttrs<AttrOffset: Count> {
    fn collect_attrs(self, attrs: &mut Vec<Option<Box<[Attribute]>>>);
}

impl<AttrOffset: Count> CollectAttrs<AttrOffset> for Nil {
    fn collect_attrs(self, _attrs: &mut Vec<Option<Box<[Attribute]>>>) {}
}

impl<List, Item, AttrOffset> CollectAttrs<AttrOffset> for Snoc<List, Item>
where
    List: CollectAttrs<AttrOffset>,
    Item: CollectAttr<AttrOffset>,
    AttrOffset: Count,
{
    fn collect_attrs(self, attrs: &mut Vec<Option<Box<[Attribute]>>>) {
        self.list.collect_attrs(attrs);
        self.item.collect_attr(attrs);
    }
}

/// A typed element view.
#[derive(Clone, Copy, Debug)]
pub struct El<Tag, Attrs = Nil, Children = Nil, NextChild = Z, NodePaths = Nil, AttrPaths = Nil> {
    attrs: Attrs,
    children: Children,
    _marker: PhantomData<(Tag, NextChild, NodePaths, AttrPaths)>,
}

/// Create an element for a tag marker.
pub const fn el<Tag>() -> El<Tag> {
    El {
        attrs: Nil,
        children: Nil,
        _marker: PhantomData,
    }
}

impl<Tag, Attrs, Children, NextChild, NodePaths, AttrPaths>
    El<Tag, Attrs, Children, NextChild, NodePaths, AttrPaths>
where
    NextChild: Nat,
    Attrs: TypeList,
    Children: TypeList,
    NodePaths: PathList,
    AttrPaths: PathList,
    LocalRoot: AppendPath<NextChild>,
{
    /// Append one attribute view.
    pub fn attr<Attr>(
        self,
        attr: Attr,
    ) -> El<
        Tag,
        Snoc<Attrs, AttrAt<Attr, AttrPaths>>,
        Children,
        NextChild,
        NodePaths,
        <Attr as AttrView>::UpdatedPaths<AttrPaths, LocalRoot>,
    >
    where
        Attr: AttrView,
    {
        El {
            attrs: Snoc {
                list: self.attrs,
                item: AttrAt {
                    attr,
                    _marker: PhantomData,
                },
            },
            children: self.children,
            _marker: PhantomData,
        }
    }

    /// Append one child. This accepts either another typed child view or any
    /// `IntoDynNode` value.
    pub fn child<Child, Marker>(
        self,
        child: Child,
    ) -> El<
        Tag,
        Attrs,
        Snoc<
            Children,
            Placed<
                <Child as IntoChild<Marker>>::Output,
                <LocalRoot as AppendPath<NextChild>>::Output,
                NodePaths,
                AttrPaths,
            >,
        >,
        S<NextChild>,
        <<<Child as IntoChild<Marker>>::Output as ChildView>::LocalNodePaths as RebaseAppendPaths<
            NodePaths,
            <LocalRoot as AppendPath<NextChild>>::Output,
        >>::Output,
        <<<Child as IntoChild<Marker>>::Output as ChildView>::LocalAttrPaths as RebaseAppendPaths<
            AttrPaths,
            <LocalRoot as AppendPath<NextChild>>::Output,
        >>::Output,
    >
    where
        Child: IntoChild<Marker>,
        <Child as IntoChild<Marker>>::Output: ChildView,
        <<Child as IntoChild<Marker>>::Output as ChildView>::LocalNodePaths:
            RebaseAppendPaths<NodePaths, <LocalRoot as AppendPath<NextChild>>::Output>,
        <<Child as IntoChild<Marker>>::Output as ChildView>::LocalAttrPaths:
            RebaseAppendPaths<AttrPaths, <LocalRoot as AppendPath<NextChild>>::Output>,
    {
        El {
            attrs: self.attrs,
            children: Snoc {
                list: self.children,
                item: Placed {
                    view: child.into_child(),
                    _marker: PhantomData,
                },
            },
            _marker: PhantomData,
        }
    }
}

/// A typed multi-root fragment view.
#[derive(Clone, Copy, Debug)]
pub struct Fragment<Children = Nil, NextChild = Z, NodePaths = Nil, AttrPaths = Nil> {
    children: Children,
    _marker: PhantomData<(NextChild, NodePaths, AttrPaths)>,
}

/// Create a multi-root fragment builder.
pub const fn fragment() -> Fragment {
    Fragment {
        children: Nil,
        _marker: PhantomData,
    }
}

impl<Children, NextChild, NodePaths, AttrPaths> Fragment<Children, NextChild, NodePaths, AttrPaths>
where
    NextChild: Nat,
    Children: TypeList,
    NodePaths: PathList,
    AttrPaths: PathList,
    LocalRoot: AppendPath<NextChild>,
{
    /// Append one root child.
    pub fn child<Child, Marker>(
        self,
        child: Child,
    ) -> Fragment<
        Snoc<
            Children,
            Placed<
                <Child as IntoChild<Marker>>::Output,
                <LocalRoot as AppendPath<NextChild>>::Output,
                NodePaths,
                AttrPaths,
            >,
        >,
        S<NextChild>,
        <<<Child as IntoChild<Marker>>::Output as ChildView>::LocalNodePaths as RebaseAppendPaths<
            NodePaths,
            <LocalRoot as AppendPath<NextChild>>::Output,
        >>::Output,
        <<<Child as IntoChild<Marker>>::Output as ChildView>::LocalAttrPaths as RebaseAppendPaths<
            AttrPaths,
            <LocalRoot as AppendPath<NextChild>>::Output,
        >>::Output,
    >
    where
        Child: IntoChild<Marker>,
        <Child as IntoChild<Marker>>::Output: ChildView,
        <<Child as IntoChild<Marker>>::Output as ChildView>::LocalNodePaths:
            RebaseAppendPaths<NodePaths, <LocalRoot as AppendPath<NextChild>>::Output>,
        <<Child as IntoChild<Marker>>::Output as ChildView>::LocalAttrPaths:
            RebaseAppendPaths<AttrPaths, <LocalRoot as AppendPath<NextChild>>::Output>,
    {
        Fragment {
            children: Snoc {
                list: self.children,
                item: Placed {
                    view: child.into_child(),
                    _marker: PhantomData,
                },
            },
            _marker: PhantomData,
        }
    }
}

/// A child view placed under a local base path and local dynamic offsets.
#[derive(Clone, Debug)]
pub struct Placed<View, BasePath, NodeOffset, AttrOffset> {
    view: View,
    _marker: PhantomData<(BasePath, NodeOffset, AttrOffset)>,
}

/// Marker for child values that are already typed child views.
pub struct ViewChild;

/// Marker for dynamic node child values.
pub struct DynamicChild<Marker>(PhantomData<Marker>);

/// Convert a value passed to `child` into a typed child view.
pub trait IntoChild<Marker = ViewChild> {
    /// Output child view.
    type Output: ChildView;

    /// Convert into a child view.
    fn into_child(self) -> Self::Output;
}

impl<V: ChildView> IntoChild<ViewChild> for V {
    type Output = V;

    fn into_child(self) -> Self::Output {
        self
    }
}

impl<N, Marker> IntoChild<DynamicChild<Marker>> for N
where
    N: IntoDynNode<Marker>,
{
    type Output = DynNode<N, Marker>;

    fn into_child(self) -> Self::Output {
        DynNode {
            node: self,
            _marker: PhantomData,
        }
    }
}

/// A dynamic node child view.
#[derive(Clone, Debug)]
pub struct DynNode<N, Marker = ()> {
    node: N,
    _marker: PhantomData<Marker>,
}

/// A single-node view that can be inserted as an element or fragment child.
pub trait ChildView: Sized {
    /// Local dynamic node paths.
    type LocalNodePaths: PathList;
    /// Local dynamic attribute paths.
    type LocalAttrPaths: PathList;
}

impl<T: StaticText> ChildView for Text<T> {
    type LocalNodePaths = Nil;
    type LocalAttrPaths = Nil;
}

impl<N, Marker> ChildView for DynNode<N, Marker>
where
    N: IntoDynNode<Marker>,
{
    type LocalNodePaths = Snoc<Nil, LocalRoot>;
    type LocalAttrPaths = Nil;
}

impl ChildView for VComponent {
    type LocalNodePaths = Snoc<Nil, LocalRoot>;
    type LocalAttrPaths = Nil;
}

impl<Tag, Attrs, Children, NextChild, NodePaths, AttrPaths> ChildView
    for El<Tag, Attrs, Children, NextChild, NodePaths, AttrPaths>
where
    NodePaths: PathList,
    AttrPaths: PathList,
{
    type LocalNodePaths = NodePaths;
    type LocalAttrPaths = AttrPaths;
}

/// Build a single template node with a concrete base path and dynamic offsets.
pub trait BuildNode<BasePath: Path, NodeOffset: Count, AttrOffset: Count> {
    /// The template node.
    const NODE: TemplateNode;
}

impl<T, BasePath, NodeOffset, AttrOffset> BuildNode<BasePath, NodeOffset, AttrOffset> for Text<T>
where
    T: StaticText,
    BasePath: Path,
    NodeOffset: Count,
    AttrOffset: Count,
{
    const NODE: TemplateNode = TemplateNode::Text { text: T::TEXT };
}

impl<N, Marker, BasePath, NodeOffset, AttrOffset> BuildNode<BasePath, NodeOffset, AttrOffset>
    for DynNode<N, Marker>
where
    N: IntoDynNode<Marker>,
    BasePath: Path,
    NodeOffset: Count,
    AttrOffset: Count,
{
    const NODE: TemplateNode = TemplateNode::Dynamic {
        id: NodeOffset::LEN,
    };
}

impl<BasePath, NodeOffset, AttrOffset> BuildNode<BasePath, NodeOffset, AttrOffset> for VComponent
where
    BasePath: Path,
    NodeOffset: Count,
    AttrOffset: Count,
{
    const NODE: TemplateNode = TemplateNode::Dynamic {
        id: NodeOffset::LEN,
    };
}

impl<Tag, Attrs, Children, NextChild, NodePaths, AttrPaths, BasePath, NodeOffset, AttrOffset>
    BuildNode<BasePath, NodeOffset, AttrOffset>
    for El<Tag, Attrs, Children, NextChild, NodePaths, AttrPaths>
where
    Tag: TagName,
    Attrs: AttrListBuild<AttrOffset>,
    Children: ChildListBuild<BasePath, NodeOffset, AttrOffset>,
    BasePath: Path,
    NodeOffset: Count,
    AttrOffset: Count,
{
    const NODE: TemplateNode = TemplateNode::Element {
        tag: Tag::NAME,
        namespace: Tag::NAMESPACE,
        attrs: Attrs::SLICE,
        children: Children::SLICE,
    };
}

/// Build a placed child with its containing element's base path and offsets.
pub trait BuildPlacedNode<ContainerBasePath: Path, NodeOffset: Count, AttrOffset: Count> {
    /// The template node.
    const NODE: TemplateNode;
}

impl<
    View,
    LocalBasePath,
    LocalNodeOffset,
    LocalAttrOffset,
    ContainerBasePath,
    NodeOffset,
    AttrOffset,
> BuildPlacedNode<ContainerBasePath, NodeOffset, AttrOffset>
    for Placed<View, LocalBasePath, LocalNodeOffset, LocalAttrOffset>
where
    View: BuildNode<
            <LocalBasePath as RebasePath<ContainerBasePath>>::Output,
            Sum<NodeOffset, LocalNodeOffset>,
            Sum<AttrOffset, LocalAttrOffset>,
        >,
    LocalBasePath: RebasePath<ContainerBasePath>,
    LocalNodeOffset: Count,
    LocalAttrOffset: Count,
    ContainerBasePath: Path,
    NodeOffset: Count,
    AttrOffset: Count,
{
    const NODE: TemplateNode = <View as BuildNode<
        <LocalBasePath as RebasePath<ContainerBasePath>>::Output,
        Sum<NodeOffset, LocalNodeOffset>,
        Sum<AttrOffset, LocalAttrOffset>,
    >>::NODE;
}

/// A list of template children.
pub trait ChildListBuild<BasePath: Path, NodeOffset: Count, AttrOffset: Count>: TypeList {
    /// The child template nodes as const storage.
    const NODES: NodeStorage;

    /// The child template nodes as a promoted static slice.
    const SLICE: &'static [TemplateNode] = Self::NODES.as_slice();
}

impl<BasePath: Path, NodeOffset: Count, AttrOffset: Count>
    ChildListBuild<BasePath, NodeOffset, AttrOffset> for Nil
{
    const NODES: NodeStorage = NodeStorage::new_with_max_size();
}

impl<List, Item, BasePath, NodeOffset, AttrOffset> ChildListBuild<BasePath, NodeOffset, AttrOffset>
    for Snoc<List, Item>
where
    List: ChildListBuild<BasePath, NodeOffset, AttrOffset>,
    Item: BuildPlacedNode<BasePath, NodeOffset, AttrOffset>,
    BasePath: Path,
    NodeOffset: Count,
    AttrOffset: Count,
{
    const NODES: NodeStorage = {
        let mut nodes = List::NODES;
        nodes.push(Item::NODE);
        nodes
    };
}

trait CollectNode<NodeOffset: Count, AttrOffset: Count> {
    fn collect_node(
        self,
        nodes: &mut Vec<Option<DynamicNode>>,
        attrs: &mut Vec<Option<Box<[Attribute]>>>,
    );
}

impl<T: StaticText, NodeOffset: Count, AttrOffset: Count> CollectNode<NodeOffset, AttrOffset>
    for Text<T>
{
    fn collect_node(
        self,
        _nodes: &mut Vec<Option<DynamicNode>>,
        _attrs: &mut Vec<Option<Box<[Attribute]>>>,
    ) {
    }
}

impl<N, Marker, NodeOffset, AttrOffset> CollectNode<NodeOffset, AttrOffset> for DynNode<N, Marker>
where
    N: IntoDynNode<Marker>,
    NodeOffset: Count,
    AttrOffset: Count,
{
    fn collect_node(
        self,
        nodes: &mut Vec<Option<DynamicNode>>,
        _attrs: &mut Vec<Option<Box<[Attribute]>>>,
    ) {
        set_slot(nodes, NodeOffset::LEN, self.node.into_dyn_node());
    }
}

impl<NodeOffset: Count, AttrOffset: Count> CollectNode<NodeOffset, AttrOffset> for VComponent {
    fn collect_node(
        self,
        nodes: &mut Vec<Option<DynamicNode>>,
        _attrs: &mut Vec<Option<Box<[Attribute]>>>,
    ) {
        set_slot(nodes, NodeOffset::LEN, DynamicNode::Component(self));
    }
}

impl<Tag, Attrs, Children, NextChild, NodePaths, AttrPaths, NodeOffset, AttrOffset>
    CollectNode<NodeOffset, AttrOffset>
    for El<Tag, Attrs, Children, NextChild, NodePaths, AttrPaths>
where
    Attrs: CollectAttrs<AttrOffset>,
    Children: CollectChildren<NodeOffset, AttrOffset>,
    NodeOffset: Count,
    AttrOffset: Count,
{
    fn collect_node(
        self,
        nodes: &mut Vec<Option<DynamicNode>>,
        attrs: &mut Vec<Option<Box<[Attribute]>>>,
    ) {
        self.attrs.collect_attrs(attrs);
        self.children.collect_children(nodes, attrs);
    }
}

trait CollectPlacedNode<ContainerNodeOffset: Count, ContainerAttrOffset: Count> {
    fn collect_placed_node(
        self,
        nodes: &mut Vec<Option<DynamicNode>>,
        attrs: &mut Vec<Option<Box<[Attribute]>>>,
    );
}

impl<View, LocalBasePath, LocalNodeOffset, LocalAttrOffset, NodeOffset, AttrOffset>
    CollectPlacedNode<NodeOffset, AttrOffset>
    for Placed<View, LocalBasePath, LocalNodeOffset, LocalAttrOffset>
where
    View: CollectNode<Sum<NodeOffset, LocalNodeOffset>, Sum<AttrOffset, LocalAttrOffset>>,
    LocalNodeOffset: Count,
    LocalAttrOffset: Count,
    NodeOffset: Count,
    AttrOffset: Count,
{
    fn collect_placed_node(
        self,
        nodes: &mut Vec<Option<DynamicNode>>,
        attrs: &mut Vec<Option<Box<[Attribute]>>>,
    ) {
        self.view.collect_node(nodes, attrs);
    }
}

trait CollectChildren<NodeOffset: Count, AttrOffset: Count> {
    fn collect_children(
        self,
        nodes: &mut Vec<Option<DynamicNode>>,
        attrs: &mut Vec<Option<Box<[Attribute]>>>,
    );
}

impl<NodeOffset: Count, AttrOffset: Count> CollectChildren<NodeOffset, AttrOffset> for Nil {
    fn collect_children(
        self,
        _nodes: &mut Vec<Option<DynamicNode>>,
        _attrs: &mut Vec<Option<Box<[Attribute]>>>,
    ) {
    }
}

impl<List, Item, NodeOffset, AttrOffset> CollectChildren<NodeOffset, AttrOffset>
    for Snoc<List, Item>
where
    List: CollectChildren<NodeOffset, AttrOffset>,
    Item: CollectPlacedNode<NodeOffset, AttrOffset>,
    NodeOffset: Count,
    AttrOffset: Count,
{
    fn collect_children(
        self,
        nodes: &mut Vec<Option<DynamicNode>>,
        attrs: &mut Vec<Option<Box<[Attribute]>>>,
    ) {
        self.list.collect_children(nodes, attrs);
        self.item.collect_placed_node(nodes, attrs);
    }
}

/// A builder target that can accept a generated attribute method.
pub trait AttributeTarget: Sized {
    /// Output target.
    type Output<Attr: AttrView>;

    /// Append one attribute view.
    fn append_attr<Attr: AttrView>(self, attr: Attr) -> Self::Output<Attr>;
}

impl<Tag, Attrs, Children, NextChild, NodePaths, AttrPaths> AttributeTarget
    for El<Tag, Attrs, Children, NextChild, NodePaths, AttrPaths>
where
    NextChild: Nat,
    Attrs: TypeList,
    Children: TypeList,
    NodePaths: PathList,
    AttrPaths: PathList,
    LocalRoot: AppendPath<NextChild>,
{
    type Output<Attr: AttrView> = El<
        Tag,
        Snoc<Attrs, AttrAt<Attr, AttrPaths>>,
        Children,
        NextChild,
        NodePaths,
        <Attr as AttrView>::UpdatedPaths<AttrPaths, LocalRoot>,
    >;

    fn append_attr<Attr: AttrView>(self, attr: Attr) -> Self::Output<Attr> {
        self.attr(attr)
    }
}

/// A value accepted by generated attribute builder methods.
pub trait IntoAttributeBuilderValue<Target, Descriptor, Marker>
where
    Target: AttributeTarget,
    Descriptor: AttributeDescriptor,
{
    /// Output target.
    type Output;

    /// Append this attribute value to a target.
    fn append_to(self, target: Target) -> Self::Output;
}

impl<Target, Descriptor, Marker, Value> IntoAttributeBuilderValue<Target, Descriptor, Marker>
    for Value
where
    Target: AttributeTarget,
    Descriptor: AttributeDescriptor,
    Value: IntoAttributeValue<Marker>,
{
    type Output = Target::Output<DynAttrs>;

    fn append_to(self, target: Target) -> Self::Output {
        target.append_attr(attr_dyn(
            Descriptor::NAME,
            self,
            Descriptor::NAMESPACE,
            Descriptor::VOLATILE,
        ))
    }
}

/// Marker used to disambiguate static attribute values.
pub struct StaticAttributeBuilderMarker;

impl<Target, Descriptor, Value>
    IntoAttributeBuilderValue<Target, Descriptor, StaticAttributeBuilderMarker>
    for StaticValue<Value>
where
    Target: AttributeTarget,
    Descriptor: AttributeDescriptor,
    Value: StaticAttributeValue,
{
    type Output = Target::Output<StaticAttr<Descriptor, Value>>;

    fn append_to(self, target: Target) -> Self::Output {
        target.append_attr(StaticAttr(PhantomData))
    }
}

/// A view that can become a `VNode`.
pub trait View: Sized {
    /// Absolute dynamic node paths.
    type NodePaths: PathList;
    /// Absolute dynamic attribute paths.
    type AttrPaths: PathList;

    /// Root template nodes as const storage.
    const ROOTS: NodeStorage;

    /// Root template nodes as a promoted static slice.
    const ROOTS_SLICE: &'static [TemplateNode] = Self::ROOTS.as_slice();

    /// Static template for this view.
    const TEMPLATE: Template = Template::new(
        Self::ROOTS_SLICE,
        <Self::NodePaths as PathList>::SLICE,
        <Self::AttrPaths as PathList>::SLICE,
    );

    /// Collect runtime values by dynamic ID.
    fn collect_view(
        self,
        nodes: &mut Vec<Option<DynamicNode>>,
        attrs: &mut Vec<Option<Box<[Attribute]>>>,
    );

    /// Convert into a `VNode` through the published public API.
    fn into_vnode(self) -> VNode {
        self.into_vnode_with_key(None)
    }

    /// Convert into a keyed `VNode`.
    fn into_vnode_with_key(self, key: Option<String>) -> VNode {
        let expected_nodes = <Self::NodePaths as TypeList>::LEN;
        let expected_attrs = <Self::AttrPaths as TypeList>::LEN;
        let mut nodes = Vec::with_capacity(expected_nodes);
        let mut attrs = Vec::with_capacity(expected_attrs);
        self.collect_view(&mut nodes, &mut attrs);
        VNode::new(
            key,
            Self::TEMPLATE,
            finish_slots(nodes, expected_nodes, "dynamic node"),
            finish_slots(attrs, expected_attrs, "dynamic attr"),
        )
    }

    /// Attach a root key.
    fn keyed(self, key: impl Into<String>) -> Keyed<Self> {
        Keyed {
            view: self,
            key: key.into(),
        }
    }
}

impl<Tag, Attrs, Children, NextChild, NodePaths, AttrPaths> View
    for El<Tag, Attrs, Children, NextChild, NodePaths, AttrPaths>
where
    Self: BuildNode<RootElementPath, Nil, Nil> + CollectNode<Nil, Nil>,
    NodePaths: RebaseAppendPaths<Nil, RootElementPath>,
    AttrPaths: RebaseAppendPaths<Nil, RootElementPath>,
{
    type NodePaths = <NodePaths as RebaseAppendPaths<Nil, RootElementPath>>::Output;
    type AttrPaths = <AttrPaths as RebaseAppendPaths<Nil, RootElementPath>>::Output;

    const ROOTS: NodeStorage = {
        let mut roots = NodeStorage::new_with_max_size();
        roots.push(<Self as BuildNode<RootElementPath, Nil, Nil>>::NODE);
        roots
    };

    fn collect_view(
        self,
        nodes: &mut Vec<Option<DynamicNode>>,
        attrs: &mut Vec<Option<Box<[Attribute]>>>,
    ) {
        self.collect_node(nodes, attrs);
    }
}

impl<Children, NextChild, NodePaths, AttrPaths> View
    for Fragment<Children, NextChild, NodePaths, AttrPaths>
where
    Children: ChildListBuild<AbsoluteRoot, Nil, Nil> + CollectChildren<Nil, Nil>,
    NodePaths: RebaseAppendPaths<Nil, AbsoluteRoot>,
    AttrPaths: RebaseAppendPaths<Nil, AbsoluteRoot>,
{
    type NodePaths = <NodePaths as RebaseAppendPaths<Nil, AbsoluteRoot>>::Output;
    type AttrPaths = <AttrPaths as RebaseAppendPaths<Nil, AbsoluteRoot>>::Output;

    const ROOTS: NodeStorage = Children::NODES;

    fn collect_view(
        self,
        nodes: &mut Vec<Option<DynamicNode>>,
        attrs: &mut Vec<Option<Box<[Attribute]>>>,
    ) {
        self.children.collect_children(nodes, attrs);
    }
}

/// A keyed view wrapper.
#[derive(Clone, Debug)]
pub struct Keyed<V> {
    view: V,
    key: String,
}

impl<V: View> View for Keyed<V> {
    type NodePaths = V::NodePaths;
    type AttrPaths = V::AttrPaths;

    const ROOTS: NodeStorage = V::ROOTS;

    fn collect_view(
        self,
        nodes: &mut Vec<Option<DynamicNode>>,
        attrs: &mut Vec<Option<Box<[Attribute]>>>,
    ) {
        self.view.collect_view(nodes, attrs);
    }

    fn into_vnode(self) -> VNode {
        let key = self.key;
        self.view.into_vnode_with_key(Some(key))
    }
}

/// Declare a static text marker or create an inline static text view.
#[macro_export]
macro_rules! static_text {
    ($value:literal) => {{
        struct Text;

        impl $crate::StaticText for Text {
            const TEXT: &'static str = $value;
        }

        $crate::text::<Text>()
    }};
    ($vis:vis struct $name:ident, $value:literal) => {
        $vis struct $name;

        impl $crate::StaticText for $name {
            const TEXT: &'static str = $value;
        }
    };
}

/// Declare a static attribute value marker or create an inline static value.
#[macro_export]
macro_rules! static_value {
    ($value:literal) => {{
        struct Value;

        impl $crate::StaticAttributeValue for Value {
            const VALUE: &'static str = $value;
        }

        $crate::static_value::<Value>()
    }};
    ($vis:vis struct $name:ident, $value:literal) => {
        $vis struct $name;

        impl $crate::StaticAttributeValue for $name {
            const VALUE: &'static str = $value;
        }
    };
}

/// A small generated-html-style module for the prototype.
pub mod html {
    use super::*;

    macro_rules! tag {
        ($fn_name:ident, $type_name:ident, $tag:literal) => {
            #[allow(non_camel_case_types)]
            pub struct $type_name;

            impl TagName for $type_name {
                const NAME: &'static str = $tag;
            }

            #[allow(non_snake_case)]
            pub const fn $fn_name() -> El<$type_name> {
                el::<$type_name>()
            }
        };
    }

    macro_rules! attr_descriptor {
        ($name:ident, $attr:literal) => {
            #[allow(non_camel_case_types)]
            pub struct $name;

            impl AttributeDescriptor for $name {
                const NAME: &'static str = $attr;
            }
        };
    }

    tag!(main, MainTag, "main");
    tag!(section, SectionTag, "section");
    tag!(aside, AsideTag, "aside");
    tag!(header, HeaderTag, "header");
    tag!(footer, FooterTag, "footer");
    tag!(article, ArticleTag, "article");
    tag!(div, DivTag, "div");
    tag!(span, SpanTag, "span");
    tag!(strong, StrongTag, "strong");
    tag!(small, SmallTag, "small");
    tag!(p, PTag, "p");
    tag!(h1, H1Tag, "h1");
    tag!(button, ButtonTag, "button");

    attr_descriptor!(ClassAttr, "class");
    attr_descriptor!(IdAttr, "id");
    attr_descriptor!(DataStatusAttr, "data-status");
    attr_descriptor!(HrefAttr, "href");
    attr_descriptor!(TitleAttr, "title");
    attr_descriptor!(TypeAttr, "type");
    attr_descriptor!(OnClickAttr, "onclick");

    /// Common HTML attributes for prototype elements.
    pub trait GlobalAttributes: AttributeTarget + Sized {
        /// Add `class`.
        fn class<Marker, Value>(
            self,
            value: Value,
        ) -> <Value as IntoAttributeBuilderValue<Self, ClassAttr, Marker>>::Output
        where
            Value: IntoAttributeBuilderValue<Self, ClassAttr, Marker>,
        {
            value.append_to(self)
        }

        /// Add `id`.
        fn id<Marker, Value>(
            self,
            value: Value,
        ) -> <Value as IntoAttributeBuilderValue<Self, IdAttr, Marker>>::Output
        where
            Value: IntoAttributeBuilderValue<Self, IdAttr, Marker>,
        {
            value.append_to(self)
        }

        /// Add `data-status`.
        fn data_status<Marker, Value>(
            self,
            value: Value,
        ) -> <Value as IntoAttributeBuilderValue<Self, DataStatusAttr, Marker>>::Output
        where
            Value: IntoAttributeBuilderValue<Self, DataStatusAttr, Marker>,
        {
            value.append_to(self)
        }

        /// Add `href`.
        fn href<Marker, Value>(
            self,
            value: Value,
        ) -> <Value as IntoAttributeBuilderValue<Self, HrefAttr, Marker>>::Output
        where
            Value: IntoAttributeBuilderValue<Self, HrefAttr, Marker>,
        {
            value.append_to(self)
        }

        /// Add `title`.
        fn title<Marker, Value>(
            self,
            value: Value,
        ) -> <Value as IntoAttributeBuilderValue<Self, TitleAttr, Marker>>::Output
        where
            Value: IntoAttributeBuilderValue<Self, TitleAttr, Marker>,
        {
            value.append_to(self)
        }

        /// Add `type`.
        fn r#type<Marker, Value>(
            self,
            value: Value,
        ) -> <Value as IntoAttributeBuilderValue<Self, TypeAttr, Marker>>::Output
        where
            Value: IntoAttributeBuilderValue<Self, TypeAttr, Marker>,
        {
            value.append_to(self)
        }

        /// Add `onclick` from a simple core event callback.
        fn onclick<T: 'static>(
            self,
            callback: impl FnMut(Event<T>) + 'static,
        ) -> <ListenerCallback<T> as IntoAttributeBuilderValue<Self, OnClickAttr, ()>>::Output
        where
            ListenerCallback<T>: IntoAttributeBuilderValue<Self, OnClickAttr, ()>,
        {
            ListenerCallback::new(callback).append_to(self)
        }
    }

    impl<T: AttributeTarget> GlobalAttributes for T {}
}

/// Common imports for using the builder syntax.
pub mod prelude {
    pub use crate::html::GlobalAttributes;
    pub use crate::{AttributeTarget, View, attr_dyn, fragment, static_value, text};
}

#[cfg(test)]
mod tests {
    use super::{html, prelude::*};

    #[test]
    fn supports_repo_style_element_builder_syntax_without_leaks() {
        let vnode = html::main()
            .class("dashboard")
            .id(static_value!("root"))
            .child(
                html::section()
                    .data_status("ready")
                    .child(static_text!("Status: "))
                    .child("online"),
            )
            .child(" tail")
            .keyed("root")
            .into_vnode();

        assert_eq!(vnode.key.as_deref(), Some("root"));
        assert_eq!(vnode.template.node_paths(), &[&[0, 0, 1][..], &[0, 1][..]]);
        assert_eq!(vnode.template.attr_paths(), &[&[0][..], &[0, 0][..]]);
        assert_eq!(vnode.dynamic_nodes.len(), 2);
        assert_eq!(vnode.dynamic_attrs.len(), 2);

        let html = dioxus_ssr::render_element(Ok(vnode));
        assert_eq!(
            html,
            r#"<main class="dashboard" id="root"><section data-status="ready">Status: online</section> tail</main>"#
        );
    }

    #[test]
    fn supports_arbitrary_attrs_and_multiple_roots_without_leaks() {
        let vnode = fragment()
            .child(
                html::main()
                    .class(static_value!("dashboard"))
                    .child("alpha"),
            )
            .child(static_text!(" | "))
            .child(
                html::aside()
                    .attr(attr_dyn("data-status", "ready", None, false))
                    .child("beta"),
            )
            .into_vnode();

        assert_eq!(vnode.template.node_paths(), &[&[0, 0][..], &[2, 0][..]]);
        assert_eq!(vnode.template.attr_paths(), &[&[2][..]]);

        let html = dioxus_ssr::render_element(Ok(vnode));
        assert_eq!(
            html,
            r#"<main class="dashboard">alpha</main> | <aside data-status="ready">beta</aside>"#
        );
    }

    #[test]
    fn collects_slots_by_id_when_attrs_are_added_after_children() {
        let vnode = html::main()
            .child(html::section().data_status("ready").child("alpha"))
            .data_status("late")
            .child("omega")
            .into_vnode();

        assert_eq!(vnode.template.node_paths(), &[&[0, 0, 0][..], &[0, 1][..]]);
        assert_eq!(vnode.template.attr_paths(), &[&[0, 0][..], &[0][..]]);

        let html = dioxus_ssr::render_element(Ok(vnode));
        assert_eq!(
            html,
            r#"<main data-status="late"><section data-status="ready">alpha</section>omega</main>"#
        );
    }
}
