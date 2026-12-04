# Claims Modernisation: Solution Overview

This document describes the target architecture for claims handling at Northwind Mutual.

## Application Inventory

| Application | Business Owner | Hosted on | Depends on | Lifecycle | Description |
| --- | --- | --- | --- | --- | --- |
| Customer Portal | Digital Channels Team | Azure App Service | Claims Engine, Identity Service | Invest | Self-service portal where customers submit and track claims. |
| Claims Engine | Claims Operations | Claims Cluster | Policy Administration System | Invest | Rules-based engine that registers and assesses claims. |
| Policy Administration System | Underwriting | Mainframe | - | Tolerate | Holds policies and cover details. |
| Payments Hub | Finance Department | Azure App Service | Policy Administration System | Migrate | Pays out settled claims. |

## Business Capabilities

- Claims Management: handling a claim from first notice to settlement
- Customer Self-Service: letting customers act without calling us
- Fraud Detection

## Integration

The Claims Engine sends settlement instructions to the Payments Hub. The Customer Portal uses the Document Store for uploaded photos. The Fraud Scoring Service is used by the Claims Engine. The Claims Triage Process is supported by the Claims Engine.

Customer Relationship Management (CRM) is owned by the Digital Channels Team. The CRM is hosted on Azure App Service.

## Not yet decided

We may replace the mainframe, but that is not part of this work.
