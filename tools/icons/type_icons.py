#!/usr/bin/env python3
"""Write the typing files for the vendor symbol sets (crates/motif-infra/packs/icons).

Every icon in each set gets an ArchiMate type and specialisation (its core
concept follows from the ArchiMate mapping), the infrastructure, VCF,
Kubernetes or agentic AI type it draws where one fits (`also`, one icon per
type in a set), and the words in a name that choose it. The rules are below,
set by set, most specific first; each set ends in a default so no icon is
ever untyped. Read the JSON this writes, not this script, to review a typing.

    python3 -I tools/icons/type_icons.py --out crates/motif-infra/packs/icons \
        --cisco <CiscoIcons> --azure <drawio>/src/main/webapp/img/lib/azure2 \
        --aws <aws-icons package> --aws-categories <aws-cats.txt> \
        --kubernetes <kubernetes/community icons> --redhat <@rhds/icons package> \
        --hashicorp <@hashicorp/flight-icons package> --simple <simple-icons package> \
        --lucide <lucide-static package>

`motif icons install <set> <same folder>` then writes each pack's pictures.
"""
import argparse, json, os, re, sys

def words_of(caption):
    return [caption.lower()]

def caption_from(stem):
    s = stem.replace("_", " ").replace("-", " ")
    s = re.sub(r"\s+", " ", s).strip()
    return s[:1].upper() + s[1:]

class Set:
    def __init__(self, id):
        self.id, self.icons, self.also_used, self.specs = id, [], set(), set()

    def add(self, file, caption, archimate, spec=None, also=(), words=None, path=None,
            colour=None, group=""):
        spec = spec or caption
        key = (archimate, spec)
        if key in self.specs:
            spec = f"{spec} ({group or file})"
            key = (archimate, spec)
        if key in self.specs:
            raise SystemExit(f"{self.id}: {archimate} {spec} twice")
        self.specs.add(key)
        also = [a for a in also if a not in self.also_used]
        self.also_used.update(also)
        i = {"file": file, "caption": caption, "archimate": archimate, "specialisation": spec}
        if also: i["also"] = also
        w = words if words is not None else words_of(caption)
        if w: i["words"] = w
        if path: i["path"] = path
        if colour: i["colour"] = colour
        if group: i["group"] = group
        self.icons.append(i)

def first(rules, text):
    """The first rule whose pattern is found in `text`: (archimate, also, spec)."""
    for pat, ty, *rest in rules:
        if re.search(pat, text):
            also = rest[0] if rest else ()
            spec = rest[1] if len(rest) > 1 else None
            return ty, list(also), spec
    return None

def write(out, meta, s):
    d = dict(meta)
    d["icons"] = s.icons
    p = os.path.join(out, f"{s.id}.json")
    with open(p, "w") as f:
        json.dump(d, f, indent=1, ensure_ascii=False)
        f.write("\n")
    print(f"{s.id}: {len(s.icons)} icons")

# ---------------------------------------------------------------- Cisco
CISCO_RULES = [
    (r"^(standing|sitting|running) (man|woman)|^man|^woman|^person|^user$|^users$", "BusinessActor"),
    (r"^generic building$|^end office$|^branch office$|^headquarters$|^small business$|^government building$|^university$|^home office$|^house$", "Facility", ["infra:Site"]),
    (r"telecommuter house|telecommuter icon", "Facility"),
    (r"^cloud$", "CommunicationNetwork", ["infra:Segment"]),
    (r"cloud|internet|^network$|^wan$|^ethernet|^ring$|token ring|fddi", "CommunicationNetwork"),
    (r"^router$", "Device", ["infra:Gateway"]),
    (r"^workgroup switch$", "Device", ["infra:Switch"]),
    (r"^firewall$", "Device", ["infra:Firewall"]),
    (r"^content switch$|content service switch|^css$|load balanc|local director|^ace$", "Device", ["infra:LoadBalancer"]),
    (r"^server$|^fileserver$|^file server$", "Device", ["infra:Host"]),
    (r"^ip$|h\.?323|^sip|protocol|^ip phone", "TechnologyInterface"),
    (r"relational database|^database", "SystemSoftware"),
    (r"^optical fiber|^radio tower|^antenna|^satellite|^dish|^microwebserver", "Equipment"),
    (r"^car$|^truck|^vehicle|^van$", "Equipment"),
    (r"^lock|^key$|certificate|^ca$|cisco ca", "Node"),
    (r"manager|director|^unity|^meetingplace|^callmanager|works|^ics$|^ipcc|^conference bridge|^softphone|^ip softphone", "SystemSoftware"),
    (r".", "Device"),
]

def cisco(src, out):
    s = Set("cisco")
    folder = os.path.join(src, "Cisco", "3015", "svg")
    for f in sorted(os.listdir(folder)):
        if not f.endswith(".svg"): continue
        stem = f[:-4]
        cap = caption_from(stem)
        ty, also, spec = first(CISCO_RULES, cap.lower())
        s.add(stem, cap, ty, spec, also, path=f"Cisco/3015/svg/{f}")
    write(out, {
        "id": "cisco", "name": "Cisco network topology icons", "version": "classic (PMS 3015)",
        "description": "Cisco's network topology icons (the classic set in Cisco blue), each typed against ArchiMate, the core and, where one fits, the infrastructure language.",
        "source": "https://www.cisco.com/c/en/us/about/brand-center/network-topology-icons.html (SVG conversion of the EPS set from https://github.com/rjrivero/CiscoIcons)",
        "licence": "Cisco: \"You may use them freely, but you may not alter them.\" No redistribution terms are stated. Bundled at the project owner's choice (2026-12-13).",
        "by_default": False,
        "notice": NOTICE["cisco"],
        "note": "Only the typing lives here. `motif icons install cisco <copy of CiscoIcons>` writes the pictures.",
    }, s)

# ---------------------------------------------------------------- Azure
AZURE_RULES = [
    (r"^virtual machine$", "Node", ["infra:VirtualMachine"]),
    (r"^kubernetes services$", "Node", ["k8s:Cluster"]),
    (r"^hosts$", "Node", ["infra:Host"]),
    (r"^virtual networks$", "CommunicationNetwork"),
    (r"^subnet$", "CommunicationNetwork", ["infra:Segment"]),
    (r"virtual networks classic|virtual wans|vnet|expressroute circuits|peering", "CommunicationNetwork"),
    (r"^firewalls$", "Node", ["infra:Firewall"]),
    (r"^load balancers$", "Node", ["infra:LoadBalancer"]),
    (r"^virtual network gateways$", "Node", ["infra:Gateway"]),
    (r"^connections$|^route tables$|^route filters$", "Path"),
    (r"network interfaces|public ip|reserved ip|ip addresses|private endpoint|service endpoint|^endpoint", "TechnologyInterface"),
    (r"^dns|traffic manager|front doors|cdn", "TechnologyService"),
    (r"resource groups?$|resource group list|subscriptions|management groups|landing zone", "Grouping"),
    (r"^location$|^region management$", "Location"),
    (r"^users?$|^user ", "BusinessActor"),
    (r"^groups$|^administrative units$|^external identities$", "BusinessRole"),
    (r"key vaults?|^keys$|ssh keys|^certificates?$", "SystemSoftware"),
    (r"^disks?|snapshots|^ssd$|managed disks", "Device"),
    (r"^file$|^files$|^folder|^image$|^images$|^media file|^code$|^templates?$|template specs|^blob|^table$|^storage queue$", "Artifact"),
    (r"sql|database|cosmos|cache for redis|postgres|mysql|mariadb|cassandra|data explorer|^table|managed instance", "SystemSoftware"),
    (r"defender (plc|rtu|meter|sensor|relay|hmi|industrial|robot|pneumatic|programable|freezer|marquee|slot|web guiding|historian|engineering|dcs)|edge hardware|modular data center|data box|stack edge|sphere$", "Device"),
    (r"^dashboard|^workbooks|^marketplace$|^portal|launch portal|management portal", "ApplicationComponent"),
]
AZURE_GROUP = {
    "compute": "Node", "containers": "Node", "databases": "SystemSoftware", "storage": "Node",
    "networking": "Node", "azure_stack": "Node", "azure_vmware_solution": "Node",
    "hybrid_multicloud": "Node", "iot": "TechnologyService", "internet_of_things": "TechnologyService",
    "identity": "TechnologyService", "security": "TechnologyService", "intune": "TechnologyService",
    "power_platform": "ApplicationComponent", "mixed_reality": "ApplicationService",
    "general": "TechnologyService", "menu": "SystemSoftware",
}

def azure(src, out):
    s = Set("azure")
    for g in sorted(os.listdir(src)):
        d = os.path.join(src, g)
        if not os.path.isdir(d): continue
        for f in sorted(os.listdir(d)):
            if not f.endswith(".svg"): continue
            stem = f[:-4]
            cap = caption_from(stem)
            hit = first(AZURE_RULES, cap.lower())
            ty, also, spec = hit if hit else (AZURE_GROUP.get(g, "TechnologyService"), [], None)
            spec = spec or (cap if cap.startswith("Azure ") else f"Azure {cap}")
            s.add(f"{g}/{stem}", cap, ty, spec, also, path=f"{g}/{f}", group=caption_from(g))
    write(out, {
        "id": "azure", "name": "Microsoft Azure icons", "version": "public service icons (draw.io azure2 library)",
        "description": "Microsoft's Azure architecture icons, each typed against ArchiMate, the core and, where one fits, the infrastructure and Kubernetes languages. Cloud services are technology services or nodes; networks, endpoints, groups and people are what they draw.",
        "source": "https://learn.microsoft.com/en-us/azure/architecture/icons/ (SVGs as in draw.io's azure2 library, https://github.com/jgraph/drawio)",
        "licence": "Microsoft: \"permits the use of these icons in architectural diagrams, training materials, or documentation. You can copy, distribute, and display the icons only for the permitted use.\" Bundled at the project owner's choice (2026-12-13).",
        "by_default": False,
        "notice": NOTICE["azure"],
        "note": "Only the typing lives here. `motif icons install azure <azure2 folder>` writes the pictures.",
    }, s)

# ---------------------------------------------------------------- AWS
AWS_CAT_TYPE = {
    "Compute": "Node", "Containers": "Node", "Storage": "Node", "Database": "SystemSoftware",
    "Databases": "SystemSoftware", "NetworkingContentDelivery": "Node", "GeneralIcons": "Node",
    "BusinessApplications": "ApplicationComponent", "EndUserComputing": "ApplicationComponent",
    "CustomerEnablement": "BusinessService", "Games": "ApplicationComponent",
    "FrontEndWebMobile": "TechnologyService", "InternetOfThings": "TechnologyService",
}
AWS_RULES = [
    (r"^amazon ec2 instance$|^instance$", "Node", ["infra:VirtualMachine"]),
    (r"^amazon elastic kubernetes service$|^amazon eks$", "Node", ["k8s:Cluster"]),
    (r"^elastic load balancing$", "Node", ["infra:LoadBalancer"]),
    (r"transit gateway$|^aws direct connect$|^aws site to site vpn$|nat gateway|internet gateway", "Node", ["infra:Gateway"]),
    (r"network firewall$", "Node", ["infra:Firewall"]),
    (r"^region$", "Location", ["infra:Region"]),
    (r"corporate ?data ?center", "Facility", ["infra:Site"]),
    (r"^(private|public) ?subnet$", "CommunicationNetwork", ["infra:Segment"]),
    (r"virtual ?private ?cloud|^amazon vpc$|^aws cloud$|^aws cloud dark$|^internet$|internet alt", "CommunicationNetwork"),
    (r"^aws account$|auto ?scaling ?group|spot ?fleet|contents$|^aws cloud ?logo|iot greengrass deployment", "Grouping"),
    (r"^users?$|^user ", "BusinessActor"),
    (r"^client$|mobile ?client|^desktop$|^camera$|^tablet|^laptop|^iot device|^sensor|^thermostat|^vehicle|^car$|^factory|^industrial pc|^generic", "Device"),
    (r"^(document|documents|folder|folders|file|files|bucket with objects|object|objects|json script|source code|ssl padlock|forums|email|metrics|logs?)$", "Artifact"),
    (r"bucket|volume|snapshot|backup vault|archive", "Node"),
    (r"^server$|^servers$|^traditional server$", "Node", ["infra:Host"]),
    (r"^database$|^disk$|^ssd$", "SystemSoftware"),
    (r"route 53|cloudfront|^amazon api gateway$|^elastic ip address$|endpoints?$|^network interface|^elastic network interface", "TechnologyInterface"),
]

def split_camel(s):
    s = s.replace("B2B", " B2B ")
    s = re.sub(r"(AWS|IoT|EC2|S3|RDS|VPC|API|SDK|ECS|EKS|EBS|EFS|FSx|SQS|SNS|ML|AI|IAM|VPN)", r" \1 ", s)
    s = re.sub(r"([a-z0-9])([A-Z])", r"\1 \2", s)
    return re.sub(r"\s+", " ", s).strip()

def aws(src, cats, out):
    s = Set("aws")
    cat_of = {}
    for line in open(cats):
        parts = line.strip().split("/")
        if len(parts) == 3:
            cat_of[parts[2][:-5].lower()] = parts[1]
    def category(stem):
        n = re.sub(r"^(AWS|Amazon)", "", stem).lower()
        best = ""
        for k in cat_of:
            if n.startswith(k) and len(k) > len(best): best = k
        return cat_of.get(best, "")
    base = os.path.join(src, "icons")
    for kind in ["architecture-service", "resource", "architecture-group", "category"]:
        d = os.path.join(base, kind)
        for f in sorted(os.listdir(d)):
            if not f.endswith(".svg"): continue
            stem = f[:-4]
            cap = split_camel(stem)
            low = cap.lower()
            cat = category(stem)
            if kind == "category":
                ty, also, spec = "Grouping", [], f"AWS {cap} services"
            else:
                hit = first(AWS_RULES, low)
                if hit:
                    ty, also, spec = hit
                elif kind == "architecture-group":
                    ty, also, spec = "Grouping", [], None
                else:
                    ty, also, spec = AWS_CAT_TYPE.get(cat, "TechnologyService"), [], None
            s.add(f"{kind}/{stem}", cap, ty, spec, also, path=f"icons/{kind}/{f}",
                  group=split_camel(cat) if cat else caption_from(kind))
    write(out, {
        "id": "aws", "name": "AWS architecture icons", "version": "2026-01-30",
        "description": "Amazon Web Services' architecture icons (services, resources, groups and categories), each typed against ArchiMate, the core and, where one fits, the infrastructure and Kubernetes languages.",
        "source": "https://aws.amazon.com/architecture/icons/ (Asset Package 01/30/2026, as SVGs in the npm package aws-icons 3.3.0)",
        "licence": "AWS permits the icons in architecture diagrams; AWS names and logos are Amazon trademarks. Bundled at the project owner's choice (2026-12-13).",
        "by_default": False,
        "notice": NOTICE["aws"],
        "note": "Only the typing lives here. `motif icons install aws <aws-icons package>` writes the pictures.",
    }, s)

# ---------------------------------------------------------------- Kubernetes
K8S = [
    # file, path, caption, archimate, k8s type
    ("pod", "resources/unlabeled/pod.svg", "Pod", "Node", "Pod"),
    ("deploy", "resources/unlabeled/deploy.svg", "Deployment", "SystemSoftware", "Deployment"),
    ("rs", "resources/unlabeled/rs.svg", "Replica set", "SystemSoftware", "ReplicaSet"),
    ("sts", "resources/unlabeled/sts.svg", "Stateful set", "SystemSoftware", "StatefulSet"),
    ("ds", "resources/unlabeled/ds.svg", "Daemon set", "SystemSoftware", "DaemonSet"),
    ("job", "resources/unlabeled/job.svg", "Job", "TechnologyProcess", "Job"),
    ("cronjob", "resources/unlabeled/cronjob.svg", "Cron job", "TechnologyProcess", "CronJob"),
    ("svc", "resources/unlabeled/svc.svg", "Service", "TechnologyInterface", "Service"),
    ("ep", "resources/unlabeled/ep.svg", "Endpoints", "TechnologyInterface", "Endpoints"),
    ("ing", "resources/unlabeled/ing.svg", "Ingress", "Node", "Ingress"),
    ("netpol", "resources/unlabeled/netpol.svg", "Network policy", "Constraint", "NetworkPolicy"),
    ("cm", "resources/unlabeled/cm.svg", "Config map", "DataObject", "ConfigMap"),
    ("secret", "resources/unlabeled/secret.svg", "Secret", "DataObject", "Secret"),
    ("pv", "resources/unlabeled/pv.svg", "Persistent volume", "Node", "PersistentVolume"),
    ("pvc", "resources/unlabeled/pvc.svg", "Persistent volume claim", "DataObject", "PersistentVolumeClaim"),
    ("sc", "resources/unlabeled/sc.svg", "Storage class", "DataObject", "StorageClass"),
    ("vol", "resources/unlabeled/vol.svg", "Volume", "DataObject", "Volume"),
    ("sa", "resources/unlabeled/sa.svg", "Service account", "BusinessRole", "ServiceAccount"),
    ("user", "resources/unlabeled/user.svg", "User", "BusinessActor", "User"),
    ("group", "resources/unlabeled/group.svg", "Group", "BusinessCollaboration", None),
    ("role", "resources/unlabeled/role.svg", "Role", "BusinessRole", "Role"),
    ("c-role", "resources/unlabeled/c-role.svg", "Cluster role", "BusinessRole", "ClusterRole"),
    ("rb", "resources/unlabeled/rb.svg", "Role binding", "DataObject", "RoleBinding"),
    ("crb", "resources/unlabeled/crb.svg", "Cluster role binding", "DataObject", "ClusterRoleBinding"),
    ("quota", "resources/unlabeled/quota.svg", "Resource quota", "Constraint", "ResourceQuota"),
    ("limits", "resources/unlabeled/limits.svg", "Limit range", "Constraint", "LimitRange"),
    ("psp", "resources/unlabeled/psp.svg", "Pod security policy", "Constraint", "PodSecurityPolicy"),
    ("hpa", "resources/unlabeled/hpa.svg", "Horizontal pod autoscaler", "TechnologyFunction", "HorizontalPodAutoscaler"),
    ("vpa", "resources/unlabeled/vpa.svg", "Vertical pod autoscaler", "TechnologyFunction", "VerticalPodAutoscaler"),
    ("crd", "resources/unlabeled/crd.svg", "Custom resource definition", "DataObject", "CustomResourceDefinition"),
    ("ns", "resources/unlabeled/ns.svg", "Namespace", "Grouping", "Namespace"),
    ("control-plane", "infrastructure_components/unlabeled/control-plane.svg", "Control plane", "SystemSoftware", "ControlPlane"),
    ("node", "infrastructure_components/unlabeled/node.svg", "Node", "Node", "Node"),
    ("etcd", "infrastructure_components/unlabeled/etcd.svg", "etcd", "SystemSoftware", "Etcd"),
    ("ca", "infrastructure_components/unlabeled/ca.svg", "Cloud controller", "SystemSoftware", None),
    ("api", "control_plane_components/labeled/api.svg", "API server", "SystemSoftware", "ApiServer"),
    ("sched", "control_plane_components/labeled/sched.svg", "Scheduler", "SystemSoftware", "Scheduler"),
    ("c-m", "control_plane_components/labeled/c-m.svg", "Controller manager", "SystemSoftware", "ControllerManager"),
    ("c-c-m", "control_plane_components/labeled/c-c-m.svg", "Cloud controller manager", "SystemSoftware", "CloudControllerManager"),
    ("kubelet", "control_plane_components/labeled/kubelet.svg", "Kubelet", "SystemSoftware", "Kubelet"),
    ("k-proxy", "control_plane_components/labeled/k-proxy.svg", "Kube proxy", "SystemSoftware", "KubeProxy"),
]

def kubernetes(src, out):
    s = Set("kubernetes")
    for file, path, cap, ty, k in K8S:
        also = [f"k8s:{k}"] if k else []
        w = [cap.lower()] + ([file] if file != cap.lower() and len(file) > 2 else [])
        s.add(file, cap, ty, f"Kubernetes {cap.lower()}" if cap in ("Service", "Node", "Role", "User", "Group", "Volume", "Job", "Secret") else cap,
              also, words=w, path=f"svg/{path}")
    write(out, {
        "id": "kubernetes", "name": "Kubernetes icons", "version": "kubernetes/community icons",
        "description": "The Kubernetes project's icons for resources and components, each typed against ArchiMate, the core and the Kubernetes and OpenShift language. OpenShift projects and routes use the namespace and ingress pictures.",
        "source": "https://github.com/kubernetes/community/tree/master/icons",
        "licence": "Apache-2.0 or CC BY 4.0 (choice of the user); this pack takes CC BY 4.0. The Kubernetes name and logo are trademarks of the Linux Foundation.",
        "by_default": False,
        "notice": NOTICE["kubernetes"],
        "note": "Only the typing lives here. `motif icons install kubernetes <kubernetes/community icons folder>` writes the pictures.",
    }, s)

# ---------------------------------------------------------------- Red Hat
REDHAT_SECTIONS = ["Hardware", "Software and technologies", "People and audiences", "Buildings and industries", "Miscellaneous / newer additions"]
REDHAT_SKIP = r"^(air-pillow|aluminum|baby|basketball|bat$|bubble|call-to-action|cardboard|clothes|craft|frozen|palm|paper-towels|pizza|soup|styrofoam|tea-kettle|tshirt|walk-shoe|yoga|run-shoe|barn|oil-|ear$|hand-closed|koala|rockstar|thought-bubble|talk-bubble|lighthouse|cursor|click|beaker|ai-chatbot-(annoyed|bewildered|sad))"
REDHAT_RULES = [
    (r"^agentic$", "ApplicationComponent", ["ai:Agent"], "AI agent"),
    (r"^ai-chatbot-happy$", "ApplicationComponent", [], "Chat assistant"),
    (r"^mcp-server$", "ApplicationComponent", ["ai:McpServer"], "MCP server"),
    (r"^model-context-protocol$", "ApplicationInterface", [], "Model Context Protocol"),
    (r"^ai-model$", "SystemSoftware", ["ai:Model"], "AI model"),
    (r"^deployed-model$", "SystemSoftware", [], "Deployed model"),
    (r"^ai-model-(registered|validated)$|^registered-model$", "Artifact"),
    (r"^model-registry$", "SystemSoftware", [], "Model registry"),
    (r"^ai-inference$", "TechnologyService", ["ai:InferenceEndpoint"], "AI inference"),
    (r"^develop-and-train$", "TechnologyProcess", [], "Model training"),
    (r"^ai-ml$|^ai-experience$", "Capability"),
    (r"sovereign", "Principle"),
    (r"^gpu$", "Device", ["ai:Accelerator"], "GPU"),
    (r"^kubernetes-pod$", "Node", ["k8s:Pod"], "Pod"),
    (r"^container$", "SystemSoftware", ["k8s:Container"], "Container"),
    (r"^container-image$", "Artifact", ["k8s:ContainerImage"], "Container image"),
    (r"^container-registry$", "SystemSoftware", ["k8s:ImageRegistry"], "Container registry"),
    (r"^operator$", "SystemSoftware", ["k8s:Operator"], "Operator"),
    (r"^cluster$", "Node", ["infra:Cluster"], "Cluster"),
    (r"^storage-classes$", "DataObject", ["k8s:StorageClass"], "Storage class"),
    (r"^container", "SystemSoftware"),
    (r"^server$", "Device", ["infra:Host"], "Server"),
    (r"^virtual-server$", "Node", ["infra:VirtualMachine"], "Virtual server"),
    (r"^hypervisor$", "SystemSoftware", [], "Hypervisor"),
    (r"^router-load-balancer$", "Device", ["infra:LoadBalancer"], "Router or load balancer"),
    (r"^firewall-a$", "Device", ["infra:Firewall"], "Firewall"),
    (r"^gateway$", "Node", ["infra:Gateway"], "Gateway"),
    (r"^datacenter$", "Facility", ["infra:Site"], "Data centre"),
    (r"^storage$", "Device", ["infra:Datastore"], "Storage"),
    (r"server|mainframe|storage", "Device"),
    (r"laptop|monitor|mobile|tablet|smartwatch|keyboard|mouse|phone|usb|memory|coaxial|circuit|^install$", "Device"),
    (r"^5g$|^wifi$|telco-cloud|^edge$|network-automation|^hub$", "CommunicationNetwork"),
    (r"^cloud$|cloud-private|hybrid-cloud|multi-cloud|cloud-services|everything-as|^platform$|serverless|sovereign-cloud", "Node"),
    (r"^api$|webhooks|^link$|link-broken|data-connections", "ApplicationInterface"),
    (r"^app|website|microservices|containerized-app|^catalog$|^skills$", "ApplicationComponent"),
    (r"automation|orchestration|management|run-pipeline|migration|modernization|backup-recovery|deploy|update|import|save|inspect", "TechnologyFunction"),
    (r"^code|command-line|completed-product|minimum-viable|product-trial|^data$|^embedded$|^bug$|vulnerability", "Artifact"),
    (r"secured|unsecured|^secured$|fingerprint|password|single-sign-on", "TechnologyFunction"),
    (r"robot", "Equipment"),
    (r"^(architect|ceo-businessleader|cio-it-decision-maker|cio-itdm|developer|instructor|sys-admin|operations|support|user|employee-badge)$", "BusinessRole"),
    (r"collaboration|community|conversation|standup|handshake|open-source", "BusinessCollaboration"),
    (r"^(city|government|home|industry|insurance|office|school|capitol-building|telecommunications|robotic-arm)$", "Facility"),
    (r"quantum|digital-transformation|it-optimization|subscription|puzzle", "Capability"),
    (r".", "ApplicationComponent"),
]

def redhat(src, out):
    s = Set("redhat")
    sec, names = None, []
    for line in open(os.path.join(src, "metadata", "standard.yaml")):
        m = re.match(r"\s*# ── (.+?) ─", line)
        if m: sec = m.group(1); continue
        m = re.match(r"\s+icon: (\S+)", line)
        if m and sec in REDHAT_SECTIONS and not re.search(REDHAT_SKIP, m.group(1)):
            names.append((m.group(1), sec))
    for name, sec in names:
        if not os.path.exists(os.path.join(src, "standard", f"{name}.svg")): continue
        cap = caption_from(name)
        ty, also, spec = first(REDHAT_RULES, name)
        s.add(name, cap, ty, spec, also, path=f"standard/{name}.svg", group=sec)
    write(out, {
        "id": "redhat", "name": "Red Hat icons", "version": "@rhds/icons 2.3.1 (standard set)",
        "description": "Red Hat's standard icons for hardware, software and technologies (cloud, containers, OpenShift building blocks, agentic AI and MCP), people and buildings, each typed against ArchiMate, the core and, where one fits, the infrastructure, Kubernetes and agentic AI languages. Red Hat's product and technology logos are not in this set.",
        "source": "https://ux.redhat.com/elements/icon/ (npm @rhds/icons 2.3.1, standard set)",
        "licence": "CC BY 4.0 (the icons); MIT (the package's code). Red Hat's product icons and logos are not included.",
        "by_default": False,
        "notice": NOTICE["redhat"],
        "note": "Only the typing lives here. `motif icons install redhat <@rhds/icons package>` writes the pictures.",
    }, s)

# ---------------------------------------------------------------- HashiCorp
HASHI = [
    ("terraform", "Terraform", "SystemSoftware", "Infrastructure as code: plans and applies changes to infrastructure"),
    ("vault", "Vault", "SystemSoftware", "Secrets management, encryption and identity"),
    ("vault-secrets", "Vault Secrets", "TechnologyService", "Managed secrets in the HashiCorp Cloud Platform"),
    ("vault-radar", "Vault Radar", "TechnologyService", "Finds secrets left in code and documents"),
    ("consul", "Consul", "SystemSoftware", "Service discovery and service mesh"),
    ("nomad", "Nomad", "SystemSoftware", "Workload scheduler and orchestrator"),
    ("packer", "Packer", "SystemSoftware", "Builds machine images"),
    ("vagrant", "Vagrant", "SystemSoftware", "Builds development environments"),
    ("boundary", "Boundary", "SystemSoftware", "Identity-based access to hosts and services"),
    ("waypoint", "Waypoint", "SystemSoftware", "Internal developer platform"),
    ("hcp", "HashiCorp Cloud Platform", "Node", "HashiCorp's managed cloud platform"),
    ("hashicorp", "HashiCorp", "BusinessActor", "The vendor"),
]

def hashicorp(src, out):
    s = Set("hashicorp")
    for file, cap, ty, _ in HASHI:
        s.add(file, cap, ty, cap, [], words=[cap.lower(), f"hashicorp {cap.lower()}"] if file not in ("hashicorp", "hcp") else [cap.lower(), "hcp"] if file == "hcp" else [cap.lower()],
              path=f"svg/{file}-color-24.svg")
    write(out, {
        "id": "hashicorp", "name": "HashiCorp product logos", "version": "@hashicorp/flight-icons 5.3.0",
        "description": "HashiCorp's product logos (Terraform, Vault, Consul, Nomad, Packer, Vagrant, Boundary, Waypoint, HCP), each typed as the software or service it is.",
        "source": "https://github.com/hashicorp/design-system (npm @hashicorp/flight-icons 5.3.0)",
        "licence": "MPL-2.0. The licence grants no rights in HashiCorp's trademarks or logos (MPL 2.0 section 2.3).",
        "by_default": False,
        "notice": NOTICE["hashicorp"],
        "note": "Only the typing lives here. `motif icons install hashicorp <@hashicorp/flight-icons package>` writes the pictures.",
    }, s)

# ---------------------------------------------------------------- Brands (Linux and technology logos)
# (file, caption, archimate, source: "flight"|"simple", words)
BRANDS = [
    # Operating systems
    ("linux", "Linux", "SystemSoftware", "flight", ["linux"]),
    ("redhat", "Red Hat Enterprise Linux", "SystemSoftware", "simple", ["rhel", "red hat enterprise linux", "red hat"]),
    ("ubuntu", "Ubuntu", "SystemSoftware", "simple", None), ("debian", "Debian", "SystemSoftware", "simple", None),
    ("fedora", "Fedora", "SystemSoftware", "simple", None), ("centos", "CentOS", "SystemSoftware", "simple", None),
    ("rockylinux", "Rocky Linux", "SystemSoftware", "simple", None), ("almalinux", "AlmaLinux", "SystemSoftware", "simple", None),
    ("suse", "SUSE Linux", "SystemSoftware", "simple", ["suse", "sles"]), ("opensuse", "openSUSE", "SystemSoftware", "simple", None),
    ("archlinux", "Arch Linux", "SystemSoftware", "simple", None), ("alpinelinux", "Alpine Linux", "SystemSoftware", "simple", None),
    ("kalilinux", "Kali Linux", "SystemSoftware", "simple", None),
    # Platforms and virtualisation
    ("redhatopenshift", "Red Hat OpenShift", "SystemSoftware", "simple", ["openshift"]),
    ("kubernetes", "Kubernetes", "SystemSoftware", "flight", ["kubernetes", "k8s"]),
    ("openstack", "OpenStack", "SystemSoftware", "flight", None), ("proxmox", "Proxmox VE", "SystemSoftware", "simple", ["proxmox"]),
    ("nutanix", "Nutanix", "SystemSoftware", "simple", None), ("vmware", "VMware", "BusinessActor", "flight", None),
    ("docker", "Docker", "SystemSoftware", "flight", None), ("podman", "Podman", "SystemSoftware", "simple", None),
    ("containerd", "containerd", "SystemSoftware", "simple", None), ("helm", "Helm", "SystemSoftware", "flight", None),
    ("istio", "Istio", "SystemSoftware", "simple", None), ("envoyproxy", "Envoy", "SystemSoftware", "simple", ["envoy"]),
    ("cilium", "Cilium", "SystemSoftware", "simple", None), ("traefikproxy", "Traefik", "SystemSoftware", "simple", ["traefik"]),
    ("ceph", "Ceph", "SystemSoftware", "simple", None), ("minio", "MinIO", "SystemSoftware", "flight", None),
    ("ansible-automation-platform", "Ansible Automation Platform", "SystemSoftware", "flight", ["ansible automation platform", "aap"]),
    ("ansible", "Ansible", "SystemSoftware", "simple", None),
    ("argo", "Argo", "SystemSoftware", "simple", ["argo cd", "argocd", "argo"]),
    # Web, data and messaging
    ("nginx", "NGINX", "SystemSoftware", "simple", None), ("apache", "Apache HTTP Server", "SystemSoftware", "simple", ["apache"]),
    ("haproxy", "HAProxy", "SystemSoftware", "simple", None), ("postgres", "PostgreSQL", "SystemSoftware", "flight", ["postgres", "postgresql"]),
    ("mysql", "MySQL", "SystemSoftware", "simple", None), ("mariadb", "MariaDB", "SystemSoftware", "simple", None),
    ("mongodb", "MongoDB", "SystemSoftware", "flight", None), ("redis", "Redis", "SystemSoftware", "simple", None),
    ("apachekafka", "Apache Kafka", "SystemSoftware", "simple", ["kafka"]), ("confluent", "Confluent", "SystemSoftware", "flight", None),
    ("rabbitmq", "RabbitMQ", "SystemSoftware", "flight", None), ("elasticsearch", "Elasticsearch", "SystemSoftware", "simple", None),
    ("keycloak", "Keycloak", "SystemSoftware", "simple", None),
    # Observability, delivery, security tools
    ("prometheus", "Prometheus", "SystemSoftware", "simple", None), ("grafana", "Grafana", "ApplicationComponent", "flight", None),
    ("datadog", "Datadog", "ApplicationComponent", "flight", None), ("splunk", "Splunk", "ApplicationComponent", "flight", None),
    ("elastic-observability", "Elastic Observability", "ApplicationComponent", "flight", None),
    ("new-relic", "New Relic", "ApplicationComponent", "flight", None), ("pager-duty", "PagerDuty", "ApplicationComponent", "flight", ["pagerduty"]),
    ("service-now", "ServiceNow", "ApplicationComponent", "flight", ["servicenow"]),
    ("git", "Git", "SystemSoftware", "flight", None), ("github", "GitHub", "ApplicationComponent", "flight", None),
    ("gitlab", "GitLab", "ApplicationComponent", "flight", None), ("jenkins", "Jenkins", "SystemSoftware", "flight", None),
    ("jfrog", "JFrog Artifactory", "SystemSoftware", "flight", ["jfrog", "artifactory"]),
    ("okta", "Okta", "ApplicationComponent", "flight", None), ("auth0", "Auth0", "ApplicationComponent", "flight", None),
    ("duo", "Duo", "ApplicationComponent", "flight", None), ("ping-identity", "Ping Identity", "ApplicationComponent", "flight", None),
    ("venafi", "Venafi", "ApplicationComponent", "flight", None), ("snyk", "Snyk", "ApplicationComponent", "flight", None),
    ("opa", "Open Policy Agent", "SystemSoftware", "flight", ["opa", "open policy agent"]),
    ("cloudflare", "Cloudflare", "TechnologyService", "simple", None),
    # Clouds (platforms you deploy onto)
    ("aws", "Amazon Web Services", "Node", "flight", ["aws", "amazon web services"]),
    ("azure", "Microsoft Azure", "Node", "flight", ["azure"]), ("gcp", "Google Cloud", "Node", "flight", ["gcp", "google cloud"]),
    ("alibaba", "Alibaba Cloud", "Node", "flight", None), ("digital-ocean", "DigitalOcean", "Node", "flight", ["digitalocean"]),
    ("linode", "Linode", "Node", "flight", None), ("oracle", "Oracle Cloud", "Node", "flight", ["oracle"]),
    # Vendors (as suppliers)
    ("cisco", "Cisco", "BusinessActor", "flight", None), ("f5", "F5", "BusinessActor", "flight", None),
    ("microsoft", "Microsoft", "BusinessActor", "flight", None), ("paloaltonetworks", "Palo Alto Networks", "BusinessActor", "simple", None),
    ("fortinet", "Fortinet", "BusinessActor", "simple", None), ("netapp", "NetApp", "BusinessActor", "simple", None),
    ("dell", "Dell", "BusinessActor", "simple", None), ("hp", "HP", "BusinessActor", "simple", None),
    ("lenovo", "Lenovo", "BusinessActor", "simple", None), ("nvidia", "NVIDIA", "BusinessActor", "simple", None),
    # AI
    ("anthropic", "Anthropic", "BusinessActor", "simple", None),
    ("claude", "Claude", "SystemSoftware", "simple", None),
    ("huggingface", "Hugging Face", "ApplicationComponent", "simple", ["hugging face"]),
    ("ollama", "Ollama", "SystemSoftware", "simple", None), ("langchain", "LangChain", "SystemSoftware", "simple", None),
    ("pytorch", "PyTorch", "SystemSoftware", "simple", None), ("tensorflow", "TensorFlow", "SystemSoftware", "simple", None),
    ("modelcontextprotocol", "Model Context Protocol", "ApplicationInterface", "simple", ["mcp", "model context protocol"]),
]

def brands(flight, simple, out):
    s = Set("brands")
    data = json.load(open(os.path.join(simple, "data", "simple-icons.json")))
    data = data if isinstance(data, list) else data["icons"]
    def slug(t):
        return re.sub(r"[^a-z0-9]", "", t.lower().replace("+", "plus").replace(".", "dot").replace("&", "and"))
    hexes = {(d.get("slug") or slug(d["title"])): d["hex"] for d in data}
    for file, cap, ty, src, w in BRANDS:
        if src == "flight":
            path = f"flight/svg/{file}-color-24.svg"
            colour = None
        else:
            path = f"simple/icons/{file}.svg"
            colour = "#" + hexes[file] if file in hexes else None
        s.add(file, cap, ty, cap, [], words=w or [cap.lower()], path=path, colour=colour,
              group="Flight icons" if src == "flight" else "Simple Icons")
    write(out, {
        "id": "brands", "name": "Linux and technology logos", "version": "flight-icons 5.3.0, simple-icons 16.41.0",
        "description": "Logos of operating systems (Linux and its distributions), platforms, databases, tools, clouds, vendors and AI products, each typed as the software, platform, service or organisation it names.",
        "source": "https://github.com/hashicorp/design-system (npm @hashicorp/flight-icons 5.3.0) and https://simpleicons.org (npm simple-icons 16.41.0)",
        "licence": "Flight icons: MPL-2.0. Simple Icons: CC0-1.0. Neither grants rights in the brands: every logo is its owner's trademark (see Simple Icons' DISCLAIMER).",
        "by_default": False,
        "notice": NOTICE["brands"],
        "folder": None,
        "note": "Only the typing lives here. `motif icons install brands <folder holding flight/ (the flight-icons package) and simple/ (the simple-icons package)>` writes the pictures.",
    }, s)

# ---------------------------------------------------------------- Agentic AI
AGENTIC = [
    ("bot", "AI agent", "ApplicationComponent", "Agent", ["agent", "ai agent", "assistant"]),
    ("workflow", "Agent orchestrator", "ApplicationComponent", "Orchestrator", ["orchestrator", "supervisor", "multi-agent"]),
    ("brain-circuit", "Language model", "SystemSoftware", "Model", ["llm", "language model", "model", "foundation model"]),
    ("package", "Model weights", "Artifact", "ModelArtifact", ["weights", "model file", "checkpoint"]),
    ("plug-zap", "Inference endpoint", "ApplicationInterface", "InferenceEndpoint", ["inference", "endpoint", "model api"]),
    ("router", "AI gateway", "Node", "AiGateway", ["ai gateway", "llm gateway", "model router"]),
    ("wrench", "Agent tool", "ApplicationService", "Tool", ["tool", "function call"]),
    ("plug", "MCP server", "ApplicationComponent", "McpServer", ["mcp server", "mcp"]),
    ("cable", "MCP client", "ApplicationComponent", "McpClient", ["mcp client"]),
    ("message-square-text", "Prompt", "DataObject", "Prompt", ["prompt", "system prompt", "instructions"]),
    ("library", "Knowledge base", "DataObject", "KnowledgeBase", ["knowledge base", "corpus", "documents"]),
    ("database-zap", "Vector store", "SystemSoftware", "VectorStore", ["vector store", "vector database", "vector db"]),
    ("binary", "Embeddings", "DataObject", "Embedding", ["embedding", "embeddings"]),
    ("brain", "Agent memory", "DataObject", "Memory", ["memory", "context"]),
    ("file-search", "Retrieval", "ApplicationFunction", "Retrieval", ["retrieval", "rag", "search"]),
    ("list-todo", "Planning", "ApplicationFunction", "Planning", ["planning", "planner"]),
    ("route", "Agent workflow", "ApplicationProcess", "Workflow", ["workflow", "pipeline", "chain"]),
    ("shield-check", "Guardrail", "Constraint", "Guardrail", ["guardrail", "safety", "policy check"]),
    ("scale", "Evaluation", "Assessment", "Evaluation", ["evaluation", "eval", "benchmark"]),
    ("user-check", "Human reviewer", "BusinessRole", "HumanReviewer", ["human in the loop", "reviewer", "approver"]),
    ("cpu", "GPU", "Device", "Accelerator", ["gpu", "accelerator", "tpu"]),
    ("activity", "AI observability", "ApplicationFunction", "Observability", ["tracing", "observability", "telemetry"]),
    ("sheet", "Dataset", "DataObject", "Dataset", ["dataset", "training data"]),
    ("sparkles", "AI capability", "Capability", None, ["ai", "generative ai", "genai"]),
    ("bot-message-square", "Chat assistant", "ApplicationComponent", None, ["chatbot", "chat assistant", "copilot"]),
]

def agentic(src, out):
    s = Set("agentic")
    for file, cap, ty, k, w in AGENTIC:
        s.add(file, cap, ty, cap, [f"ai:{k}"] if k else [], words=w, path=f"icons/{file}.svg")
    write(out, {
        "id": "agentic", "name": "Agentic AI symbols", "version": "lucide-static 1.91.0",
        "description": "Symbols for agentic AI designs: agents, orchestrators, models, inference endpoints, AI gateways, tools, MCP servers and clients, prompts, knowledge bases, vector stores, memory, retrieval, guardrails, evaluations and human review, each typed against ArchiMate, the core and the agentic AI language.",
        "source": "https://lucide.dev (npm lucide-static 1.91.0)",
        "licence": "ISC (Lucide); parts MIT (Feather).",
        "by_default": False,
        "notice": NOTICE["agentic"],
        "note": "Only the typing lives here. `motif icons install agentic <lucide-static package>` writes the pictures.",
    }, s)

TYPING = "The typing (what each icon means in ArchiMate, the core and Motif's other languages) is `crates/motif-infra/packs/icons/{id}.json`, written by `tools/icons/type_icons.py`. `pack.json` is generated from it: rebuild with\n\n    motif icons install {id} <copy of the set> --into crates/motif-pack/packs\n"
NOTICE = {
 "cisco": "# Cisco network topology icons\n\nThe pictures in `images/` are Cisco's network topology icons (the classic set in Cisco blue, PMS 3015), from https://www.cisco.com/c/en/us/about/brand-center/network-topology-icons.html, as SVG conversions of Cisco's EPS files made by https://github.com/rjrivero/CiscoIcons. Cisco says: \"You may use them freely, but you may not alter them.\" It gives no terms on redistribution. Each SVG was only cleaned (scripts and the document type removed) and cropped to its drawing; the drawing is unchanged. Cisco and the Cisco logo are trademarks of Cisco Systems, Inc. They are included at the project owner's choice (2026-12-13); check the terms before distributing Motif outside the team.\n\n" + TYPING.format(id="cisco"),
 "azure": "# Microsoft Azure icons\n\nThe pictures in `images/` are Microsoft's Azure architecture icons (https://learn.microsoft.com/en-us/azure/architecture/icons/), as published in draw.io's `azure2` library (https://github.com/jgraph/drawio). Microsoft's terms: \"Microsoft permits the use of these icons in architectural diagrams, training materials, or documentation. You can copy, distribute, and display the icons only for the permitted use unless granted explicit permission by Microsoft. Microsoft reserves all other rights.\" Azure and the product names are Microsoft trademarks. They are included at the project owner's choice (2026-12-13), for drawing architecture diagrams; check the terms before distributing Motif outside the team.\n\n" + TYPING.format(id="azure"),
 "aws": "# AWS architecture icons\n\nThe pictures in `images/` are Amazon Web Services' architecture icons (Asset Package 01/30/2026, https://aws.amazon.com/architecture/icons/), as SVGs in the npm package `aws-icons` 3.3.0 (https://github.com/MKAbuMattar/aws-icons). AWS offers the icons for architecture diagrams; AWS and the service names and logos are trademarks of Amazon.com, Inc. or its affiliates (https://aws.amazon.com/trademark-guidelines/). They are included at the project owner's choice (2026-12-13); check the terms before distributing Motif outside the team.\n\n" + TYPING.format(id="aws"),
 "kubernetes": "# Kubernetes icons\n\nThe pictures in `images/` are the Kubernetes project's icons (https://github.com/kubernetes/community/tree/master/icons), licensed Apache-2.0 or CC BY 4.0 at the user's choice; this pack uses them under CC BY 4.0 (https://creativecommons.org/licenses/by/4.0/). Credit: the Kubernetes Authors. Each SVG was cleaned and cropped; nothing else was changed. Kubernetes is a registered trademark of the Linux Foundation.\n\n" + TYPING.format(id="kubernetes"),
 "redhat": "# Red Hat icons\n\nThe pictures in `images/` are icons from Red Hat's standard icon set (Red Hat Design System, npm `@rhds/icons` 2.3.1, https://ux.redhat.com/elements/icon/), licensed CC BY 4.0 (https://creativecommons.org/licenses/by/4.0/). Credit: © Red Hat, Inc. Each SVG was cleaned and cropped; nothing else was changed. Red Hat's product and technology icons and logos are not included (Red Hat keeps those for its own brand use). Red Hat and OpenShift are trademarks of Red Hat, Inc.\n\n" + TYPING.format(id="redhat"),
 "hashicorp": "# HashiCorp product logos\n\nThe pictures in `images/` are HashiCorp's product logos from the Flight icon set (npm `@hashicorp/flight-icons` 5.3.0, https://github.com/hashicorp/design-system), licensed MPL-2.0 (https://mozilla.org/MPL/2.0/; Copyright (c) 2021 HashiCorp, Inc). The source form of each file is the cleaned SVG here. The licence grants no rights in HashiCorp's trademarks, service marks or logos (MPL 2.0 section 2.3): Terraform, Vault, Consul, Nomad, Packer, Vagrant, Boundary, Waypoint and HCP are HashiCorp's trademarks.\n\n" + TYPING.format(id="hashicorp"),
 "brands": "# Linux and technology logos\n\nThe pictures in `images/` are logos from two sets:\n\n- HashiCorp's Flight icons (npm `@hashicorp/flight-icons` 5.3.0), licensed MPL-2.0 (https://mozilla.org/MPL/2.0/; Copyright (c) 2021 HashiCorp, Inc): the files from `flight/`.\n- Simple Icons (npm `simple-icons` 16.41.0, https://simpleicons.org), CC0-1.0, drawn in each brand's colour: the files from `simple/`.\n\nNeither licence grants rights in the brands. Every logo is a trademark of its owner (Linux is a registered trademark of Linus Torvalds; Red Hat, OpenShift and Ansible of Red Hat, Inc.; and so on), shown here to name the product in a diagram. See Simple Icons' DISCLAIMER.md.\n\n" + TYPING.format(id="brands"),
 "agentic": "# Agentic AI symbols\n\nThe pictures in `images/` are icons from Lucide (npm `lucide-static` 1.91.0, https://lucide.dev), licensed ISC; some are from Feather, licensed MIT. Copyright (c) for portions of Lucide are held by Cole Bemis 2013-2022 as part of Feather (MIT); all other copyright (c) for Lucide are held by Lucide Contributors 2022.\n\n" + TYPING.format(id="agentic"),
}

def main():
    a = argparse.ArgumentParser()
    a.add_argument("--out", required=True)
    for k in ["cisco", "azure", "aws", "aws-categories", "kubernetes", "redhat", "hashicorp", "simple", "lucide"]:
        a.add_argument(f"--{k}")
    o = a.parse_args()
    if o.cisco: cisco(o.cisco, o.out)
    if o.azure: azure(o.azure, o.out)
    if o.aws: aws(o.aws, o.aws_categories, o.out)
    if o.kubernetes: kubernetes(o.kubernetes, o.out)
    if o.redhat: redhat(o.redhat, o.out)
    if o.hashicorp: hashicorp(o.hashicorp, o.out)
    if o.hashicorp and o.simple: brands(o.hashicorp, o.simple, o.out)
    if o.lucide: agentic(o.lucide, o.out)

if __name__ == "__main__":
    main()
