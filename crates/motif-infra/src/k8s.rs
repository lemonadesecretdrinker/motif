//! Kubernetes and Red Hat OpenShift as a vendor language on the
//! infrastructure language and the core. Clusters, nodes and namespaces
//! specialise the infrastructure types; workloads, services, configuration
//! and access control specialise core concepts. OpenShift's own kinds
//! (project, route, image stream, build config) sit beside the Kubernetes
//! kinds they extend.

use crate::vendor::{self, vt, VendorType};
use motif_meta::mapping::MappingTable;
use motif_meta::{MetamodelPackage, TypeRef};
use std::sync::Arc;

pub const PREFIX: &str = "k8s";
pub const VERSION: &str = "1.34";

pub fn t(name: &str) -> TypeRef {
    TypeRef::new(PREFIX, name)
}

pub const TYPES: &[VendorType] = &[
    vt(
        "Cluster",
        "infra:Cluster",
        "A Kubernetes or OpenShift cluster: a control plane and its worker nodes",
    ),
    vt(
        "ControlPlane",
        "infra:PlatformService",
        "The control plane: API server, scheduler, controllers and etcd",
    ),
    vt(
        "ApiServer",
        "infra:PlatformService",
        "The Kubernetes API server, the front door to the cluster",
    ),
    vt(
        "Etcd",
        "infra:PlatformService",
        "etcd, the cluster's key-value store of record",
    ),
    vt(
        "Scheduler",
        "infra:PlatformService",
        "The scheduler, which places pods on nodes",
    ),
    vt(
        "ControllerManager",
        "infra:PlatformService",
        "The controller manager, which runs the built-in controllers",
    ),
    vt(
        "CloudControllerManager",
        "infra:PlatformService",
        "The controller that joins the cluster to its cloud",
    ),
    vt(
        "Kubelet",
        "core:Component",
        "The agent on each node that runs the pods given to it",
    ),
    vt(
        "KubeProxy",
        "core:Component",
        "The network proxy on each node that carries service traffic",
    ),
    vt(
        "Node",
        "infra:Host",
        "A worker or control plane node: a host or virtual machine in the cluster",
    ),
    vt(
        "Namespace",
        "infra:ManagementScope",
        "A namespace: a named scope for names, quotas and access",
    ),
    vt(
        "Project",
        "infra:ManagementScope",
        "An OpenShift project: a namespace with its own users and policies",
    ),
    vt(
        "Pod",
        "core:Node",
        "A pod: one or more containers that run together on a node",
    ),
    vt(
        "Container",
        "core:Node",
        "A container: an isolated process running one image",
    ),
    vt(
        "Deployment",
        "core:Component",
        "A deployment: a stateless workload kept at a number of replicas",
    ),
    vt(
        "ReplicaSet",
        "core:Component",
        "A replica set: keeps a number of identical pods running",
    ),
    vt(
        "StatefulSet",
        "core:Component",
        "A stateful set: a workload whose pods keep their names and storage",
    ),
    vt(
        "DaemonSet",
        "core:Component",
        "A daemon set: one pod on every (or every chosen) node",
    ),
    vt("Job", "core:Process", "A job: pods that run to completion"),
    vt(
        "CronJob",
        "core:Process",
        "A cron job: a job run on a schedule",
    ),
    vt(
        "Service",
        "core:Interface",
        "A service: a stable name and address in front of a set of pods",
    ),
    vt(
        "Endpoints",
        "core:Interface",
        "The addresses behind a service",
    ),
    vt(
        "Ingress",
        "infra:LoadBalancer",
        "An ingress: HTTP routing from outside the cluster to services",
    ),
    vt(
        "Route",
        "infra:LoadBalancer",
        "An OpenShift route: exposes a service at a host name",
    ),
    vt(
        "NetworkPolicy",
        "infra:Firewall",
        "A network policy: which pods may talk to which",
    ),
    vt(
        "ConfigMap",
        "core:Information",
        "A config map: configuration given to pods",
    ),
    vt(
        "Secret",
        "core:Information",
        "A secret: credentials or keys given to pods",
    ),
    vt(
        "PersistentVolume",
        "infra:Datastore",
        "A persistent volume: a piece of storage in the cluster",
    ),
    vt(
        "PersistentVolumeClaim",
        "core:Information",
        "A persistent volume claim: a pod's request for storage",
    ),
    vt(
        "StorageClass",
        "core:Information",
        "A storage class: a kind of storage volumes are made from",
    ),
    vt(
        "Volume",
        "core:Information",
        "A volume mounted into a pod's containers",
    ),
    vt(
        "ServiceAccount",
        "core:Role",
        "A service account: the identity a pod acts as",
    ),
    vt("User", "core:Role", "A user or group known to the cluster"),
    vt("Role", "core:Role", "A role: permissions in one namespace"),
    vt(
        "ClusterRole",
        "core:Role",
        "A cluster role: permissions across the cluster",
    ),
    vt(
        "RoleBinding",
        "core:Information",
        "A role binding: grants a role to users or service accounts",
    ),
    vt(
        "ClusterRoleBinding",
        "core:Information",
        "A cluster role binding: grants a cluster role",
    ),
    vt(
        "ResourceQuota",
        "core:Constraint",
        "A resource quota: limits on what a namespace may use",
    ),
    vt(
        "LimitRange",
        "core:Constraint",
        "A limit range: default and largest sizes for pods",
    ),
    vt(
        "PodSecurityPolicy",
        "core:Constraint",
        "A pod security policy or admission rule",
    ),
    vt(
        "HorizontalPodAutoscaler",
        "core:Function",
        "Scales a workload's replicas with its load",
    ),
    vt(
        "VerticalPodAutoscaler",
        "core:Function",
        "Resizes a workload's pods with their use",
    ),
    vt(
        "CustomResourceDefinition",
        "core:Information",
        "A custom resource definition: a new kind of object for the API",
    ),
    vt(
        "Operator",
        "core:Component",
        "An operator: a controller that runs a product on the cluster",
    ),
    vt("ContainerImage", "core:Deployable", "A container image"),
    vt(
        "ImageRegistry",
        "infra:PlatformService",
        "A container image registry, such as Quay or the OpenShift registry",
    ),
    vt(
        "ImageStream",
        "core:Information",
        "An OpenShift image stream: tracked tags of an image",
    ),
    vt(
        "BuildConfig",
        "core:Process",
        "An OpenShift build config: how images are built from source",
    ),
    vt(
        "HelmChart",
        "core:Deployable",
        "A Helm chart: a packaged application for Kubernetes",
    ),
    vt(
        "ServiceMesh",
        "infra:PlatformService",
        "A service mesh, such as Istio or OpenShift Service Mesh",
    ),
    vt(
        "VirtualMachine",
        "infra:VirtualMachine",
        "A virtual machine run by KubeVirt or OpenShift Virtualization",
    ),
];

pub fn package() -> Arc<MetamodelPackage> {
    vendor::package(PREFIX, "Kubernetes and OpenShift", VERSION, TYPES)
}

pub fn mapping() -> MappingTable {
    vendor::mapping(PREFIX, TYPES)
}
