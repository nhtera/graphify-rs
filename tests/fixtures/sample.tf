# Sample Terraform fixture used by HCL parser tests.

terraform {
  required_version = ">= 1.0"
  required_providers {
    aws = {
      source  = "hashicorp/aws"
      version = "~> 5.0"
    }
  }
}

variable "region" {
  type        = string
  description = "AWS region to deploy into"
  default     = "us-east-1"
}

variable "bucket_name" {
  type    = string
  default = "graphify-artifacts"
}

data "aws_ami" "latest_ubuntu" {
  most_recent = true
  owners      = ["099720109477"]
}

resource "aws_s3_bucket" "artifacts" {
  bucket = var.bucket_name
}

resource "aws_s3_bucket_versioning" "artifacts" {
  bucket = aws_s3_bucket.artifacts.id

  versioning_configuration {
    status = "Enabled"
  }
}

resource "aws_instance" "app" {
  ami           = data.aws_ami.latest_ubuntu.id
  instance_type = "t3.micro"
}

module "vpc" {
  source = "./modules/vpc"
}

module "iam" {
  source = "./modules/iam"
}

output "bucket_id" {
  value       = aws_s3_bucket.artifacts.id
  description = "The S3 bucket ID"
}

output "instance_ip" {
  value = aws_instance.app.public_ip
}
