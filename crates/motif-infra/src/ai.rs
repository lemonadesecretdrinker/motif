//! Agentic AI as a language on the core: agents, the models they call, the
//! tools and MCP servers they use, their memory and knowledge, guardrails
//! and evaluations. Each type specialises a core concept (an agent is a
//! component, a guardrail a constraint), so agentic designs join the rest
//! of the model and translate to ArchiMate, C4 and SysML through the core.

use crate::vendor::{self, vt, VendorType};
use motif_meta::mapping::MappingTable;
use motif_meta::{MetamodelPackage, TypeRef};
use std::sync::Arc;

pub const PREFIX: &str = "ai";
pub const VERSION: &str = "0.1";

pub fn t(name: &str) -> TypeRef {
    TypeRef::new(PREFIX, name)
}

pub const TYPES: &[VendorType] = &[
    vt(
        "Agent",
        "core:Component",
        "An AI agent: software that plans and acts toward a goal with a language model and tools",
    ),
    vt(
        "Orchestrator",
        "core:Component",
        "Coordinates several agents or steps toward one task",
    ),
    vt(
        "Model",
        "core:Component",
        "A language or other machine learning model, as it runs",
    ),
    vt(
        "ModelArtifact",
        "core:Deployable",
        "A model's weights and files, as deployed",
    ),
    vt(
        "InferenceEndpoint",
        "core:Interface",
        "Where a model is called: an API or local endpoint",
    ),
    vt(
        "AiGateway",
        "infra:Gateway",
        "A gateway in front of models: routing, keys, limits and logging",
    ),
    vt(
        "Tool",
        "core:Service",
        "Something an agent can call to act or to find things out",
    ),
    vt(
        "McpServer",
        "core:Component",
        "A Model Context Protocol server that offers tools, resources and prompts",
    ),
    vt(
        "McpClient",
        "core:Component",
        "The part of a host that connects to MCP servers",
    ),
    vt(
        "Prompt",
        "core:Information",
        "Instructions given to a model",
    ),
    vt(
        "KnowledgeBase",
        "core:Information",
        "Documents or data an agent draws on",
    ),
    vt(
        "VectorStore",
        "infra:Datastore",
        "A store of embeddings for similarity search",
    ),
    vt(
        "Embedding",
        "core:Information",
        "Text or data turned into vectors",
    ),
    vt(
        "Memory",
        "core:Information",
        "What an agent keeps between steps or sessions",
    ),
    vt(
        "Retrieval",
        "core:Function",
        "Finding the right knowledge for a request (retrieval-augmented generation)",
    ),
    vt("Planning", "core:Function", "Breaking a goal into steps"),
    vt(
        "Workflow",
        "core:Process",
        "A fixed sequence of model calls and tool use",
    ),
    vt(
        "Guardrail",
        "core:Constraint",
        "A check on what goes into or comes out of a model",
    ),
    vt(
        "Evaluation",
        "core:Assessment",
        "A test of a model's or agent's output against criteria",
    ),
    vt(
        "HumanReviewer",
        "core:Role",
        "A person who approves or corrects an agent's work",
    ),
    vt(
        "Accelerator",
        "core:Equipment",
        "A GPU or other accelerator that runs models",
    ),
    vt(
        "Observability",
        "core:Function",
        "Traces, logs and costs of model and agent runs",
    ),
    vt(
        "Dataset",
        "core:Information",
        "Data used to train, tune or test a model",
    ),
];

pub fn package() -> Arc<MetamodelPackage> {
    vendor::package(PREFIX, "Agentic AI", VERSION, TYPES)
}

pub fn mapping() -> MappingTable {
    vendor::mapping(PREFIX, TYPES)
}
