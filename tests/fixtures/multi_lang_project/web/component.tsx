import React from "react";

interface CardProps {
    title: string;
    description: string;
}

export function Card({ title, description }: CardProps) {
    return (
        <div className="card">
            <h2>{title}</h2>
            <p>{description}</p>
        </div>
    );
}

export function Badge({ label }: { label: string }) {
    return <span className="badge">{label}</span>;
}
